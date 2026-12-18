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
/// nsh's own override, then the terminal's own claims; a Windows console that
/// claims nothing is true colour).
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
            // A Windows console draws 24-bit colour (conhost since Windows 10 1703, Windows Terminal), and
            // most ways of opening one set none of the above: a shortcut, `start`, a console handed to
            // Windows Terminal. `NSH_TUI_COLORS` still says otherwise.
            _ if cfg!(windows) => ColorDepth::TrueColor,
            _ => ColorDepth::Ansi16,
        }
    };
    // In true colour the ADE draws its own page (the boards' graphite), whatever the terminal's theme:
    // nsh takes it as the terminal's surfaces, so its grays are steps over it, and `graphite` paints it.
    if caps.colors == ColorDepth::TrueColor {
        caps.background_color = Some(PAGE);
        caps.foreground_color = Some(INK);
    }
    caps
}

/// The boards' page and ink (design tokens `--term-bg`, `--ink`, theme graphite).
const PAGE: [u8; 3] = [0x0d, 0x0e, 0x10];
const INK: [u8; 3] = [0xde, 0xe0, 0xe2];

/// The frame's last pass in true colour: the boards' colours where nsh drew the terminal's own. The page
/// and the ink where it left the terminal's defaults, and each ANSI accent as the design system's colour of
/// that hue (`--accent-ink`, `--sem-change`, `--sem-add`, `--sem-attn`, `--sem-del`, `--sem-live`). It is
/// the ADE's theme, so an agent's own ANSI colours take it too; what a program draws in RGB stays as it is.
///
/// `icons`: each launcher's glyph and its brand's colour (decision 0162 §5). nsh draws a text's colour as the
/// accent of its hue (Claude's orange as the theme's amber), so a launcher's glyph in an accent takes its own
/// colour here. A glyph the theme also uses in an accent elsewhere (a status mark) takes it too.
pub fn graphite(buffer: &mut ratatui_core::buffer::Buffer, icons: &[(String, [u8; 3])]) {
    use ratatui_core::style::Color;
    let rgb = |[r, g, b]: [u8; 3]| Color::Rgb(r, g, b);
    let token = |c: Color, default: [u8; 3]| match c {
        Color::Reset => rgb(default),
        Color::Magenta | Color::LightMagenta => rgb([0xc3, 0x9a, 0xfc]),
        Color::Blue | Color::LightBlue => rgb([0x5e, 0x9c, 0xf5]),
        Color::Green | Color::LightGreen => rgb([0x57, 0xc9, 0x8a]),
        Color::Yellow | Color::LightYellow => rgb([0xd9, 0xa4, 0x41]),
        Color::Red | Color::LightRed => rgb([0xe0, 0x6c, 0x7a]),
        Color::Cyan | Color::LightCyan => rgb([0x3f, 0xb6, 0xc4]),
        Color::DarkGray | Color::Gray => rgb([0x8a, 0x8b, 0x8c]),
        Color::White => rgb(INK),
        Color::Black => rgb(PAGE),
        other => other,
    };
    // Worked out once a frame, not once a cell: the three fades, and each background's fill the first time
    // it is met. A screen holds a handful of backgrounds and ten thousand cells: matched cell by cell, this
    // pass was nine tenths of a frame.
    let (muted, faint, line) = (fade(MUTED_SHARE), fade(FAINT_SHARE), fade(BORDER_SHARE));
    let mut fills: Vec<([u8; 3], Option<Fill>)> = Vec::new();
    let accent = |c: Color| {
        matches!(
            c,
            Color::Magenta
                | Color::LightMagenta
                | Color::Blue
                | Color::LightBlue
                | Color::Green
                | Color::LightGreen
                | Color::Yellow
                | Color::LightYellow
                | Color::Red
                | Color::LightRed
                | Color::Cyan
                | Color::LightCyan
        )
    };
    for cell in &mut buffer.content {
        if accent(cell.fg)
            && let Some((_, own)) = icons.iter().find(|(glyph, _)| glyph == cell.symbol())
        {
            cell.fg = rgb(*own);
        }
        cell.fg = token(cell.fg, INK);
        cell.bg = token(cell.bg, PAGE);
        // nsh draws every secondary grey as one of two fades of the ink, and a rule or a frame as a third:
        // the boards' `--ink-3`, and `--ink-4` for the dim text and the lines.
        if let Color::Rgb(r, g, b) = cell.fg {
            if [r, g, b] == muted {
                cell.fg = rgb(INK_3);
            } else if [r, g, b] == faint || [r, g, b] == line {
                cell.fg = rgb(INK_4);
            }
        }
        // nsh draws a saturated fill as a tint of it; the boards' own colour for that fill goes in its place.
        // The page itself is no fill of anything.
        let fill = match cell.bg {
            Color::Rgb(r, g, b) if [r, g, b] != PAGE => {
                match fills.iter().find(|(bg, _)| *bg == [r, g, b]) {
                    Some((_, known)) => *known,
                    None => {
                        let found = board_fill([r, g, b]);
                        fills.push(([r, g, b], found));
                        found
                    }
                }
            }
            _ => None,
        };
        if let Some((fill, on)) = fill {
            cell.bg = rgb(fill);
            if let Some(on) = on {
                cell.fg = rgb(on);
            }
        }
    }
}

/// `--ink-3` (muted) and `--ink-4` (dim): the boards' secondary greys.
const INK_3: [u8; 3] = [0x8a, 0x8b, 0x8c];
const INK_4: [u8; 3] = [0x68, 0x69, 0x6b];
/// How far nsh's secondary and faint text sit from the page toward the ink (nsh-platform-tui 0.6.1
/// `palette`: `MUTED_SHARE`, `FAINT_SHARE`).
const MUTED_SHARE: f32 = 0.50;
const FAINT_SHARE: f32 = 0.35;
/// A rule's or a frame's line (nsh's `BORDER_SHARE`).
const BORDER_SHARE: f32 = 0.22;

/// nsh's fade of the ink at `share`, as it rounds it.
fn fade(share: f32) -> [u8; 3] {
    std::array::from_fn(|i| {
        let (page, ink) = (f32::from(PAGE[i]), f32::from(INK[i]));
        (page + (ink - page) * share).round() as u8
    })
}

/// A fill the boards draw, and its text's colour when the fill sets it (a primary button).
type Fill = ([u8; 3], Option<[u8; 3]>);

/// `--accent-fill` and `--accent-on`: a primary button's fill and its text.
const PRIMARY: [u8; 3] = [0xb0, 0x82, 0xf7];
const ON_PRIMARY: [u8; 3] = [0x0d, 0x0d, 0x0f];

/// nsh's ladder of surfaces over the page, and how much of a saturated fill its band takes: a control's,
/// then an opaque box's (nsh-platform-tui 0.6.1 `palette`: `LADDER`, `TINT_SHARE`, `SOLID_TINT_SHARE`).
const LADDER: [f32; 7] = [0.0, 0.03, 0.07, 0.11, 0.16, 0.21, 0.26];
const TINT_SHARES: [f32; 2] = [0.2, 0.5];
/// The hues the shell's tints go in as (`ui/sdk/ui.tsx` `tint`), and the boards' tint for each: over the
/// page (`--term-bg`), and over a panel where the design has one (`*P`).
/// A hue, its tint over the page, its tint over a panel.
type Tint = ([u8; 3], [u8; 3], Option<[u8; 3]>);
const TINTS: [Tint; 6] = [
    (
        [0x57, 0xc9, 0x8a],
        [0x19, 0x2c, 0x24],
        Some([0x26, 0x39, 0x31]),
    ), // bgOk
    (
        [0xd9, 0xa4, 0x41],
        [0x32, 0x29, 0x19],
        Some([0x3f, 0x36, 0x26]),
    ), // bgAt
    (
        [0xe0, 0x6c, 0x7a],
        [0x33, 0x1f, 0x23],
        Some([0x40, 0x2c, 0x30]),
    ), // bgEr
    ([0x3f, 0xb6, 0xc4], [0x16, 0x2c, 0x30], None), // bgLv
    ([0xc3, 0x9a, 0xfc], [0x2c, 0x1c, 0x3e], None), // bgAc
    (
        [0xa0, 0x70, 0xf0],
        [0x20, 0x17, 0x2c],
        Some([0x2e, 0x25, 0x3a]),
    ), // sel
];

/// The step of nsh's ladder `bg` is `hue`'s band over, if it is one (give or take the rounding).
fn band_level(bg: [u8; 3], hue: [u8; 3]) -> Option<usize> {
    LADDER.iter().position(|step| {
        TINT_SHARES.iter().any(|share| {
            (0..3).all(|i| {
                let (page, ink) = (f32::from(PAGE[i]), f32::from(INK[i]));
                let under = (page + (ink - page) * step).round();
                let band = under + (f32::from(hue[i]) - under) * share;
                (f32::from(bg[i]) - band).abs() <= 1.0
            })
        })
    })
}

/// The boards' fill (and its text's colour, for a primary button) where `bg` is nsh's band for one of
/// the fills the shell draws: the solid primary, or a tint over the page or over a panel.
fn board_fill(bg: [u8; 3]) -> Option<Fill> {
    if band_level(bg, PRIMARY).is_some() {
        return Some((PRIMARY, Some(ON_PRIMARY)));
    }
    TINTS.iter().find_map(|(hue, over_page, over_panel)| {
        let level = band_level(bg, *hue)?;
        // Over a panel with no token of its own: the page's tint, lifted as the panel is.
        let lifted = |i: usize| {
            let lift = (f32::from(INK[i]) - f32::from(PAGE[i])) * LADDER[level];
            over_page[i].saturating_add(lift.round() as u8)
        };
        let fill = match level {
            0 => *over_page,
            _ => over_panel.unwrap_or([lifted(0), lifted(1), lifted(2)]),
        };
        Some((fill, None))
    })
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
    let truecolor = caps.colors == ColorDepth::TrueColor;
    let leader = crate::layout::parse_leader(&config.leader).ok_or_else(|| {
        io::Error::other(format!(
            "`[keys] leader = \"{}\"` in config-ade.toml is not a key: write it like `ctrl+space` or `ctrl+b`",
            config.leader
        ))
    })?;
    let mut options = AppOptions::default();
    options.capabilities = caps.clone();
    options.host = (*core.shell).clone();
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
    let mut stats = Stats::new();
    // What the shell holds, for the stats file: nsh reads it after each idle collection. Its own line shows too.
    if stats.out.is_some() {
        shell.set_fps_monitor(true);
    }
    loop {
        if std::mem::take(&mut core.shared.lock().rescan) {
            views.rescan(core, config);
        }
        views.tick(core);
        let list = views.describe();
        let changed = list != announced;
        if changed {
            core.shared.lock().views = list.clone();
            let _ = core.shell.send("views", list.clone());
            announced = list;
        }
        stats.pass(changed);
        if stats.due()
            && let Some(m) = shell.perf_monitor().and_then(|p| p.snapshot().memory)
        {
            stats.memory = format!(
                "js_heap={} js_objects={} nodes={} node_ids={}",
                m.js_heap, m.js_objects, m.nodes, m.node_ids
            );
        }
        // The screen is taken, not copied (audit 2026-12-17 P10).
        let (screen, quit, body, icons) = {
            let s = core.shared.lock();
            (
                std::sync::Arc::clone(&s.screen),
                s.quit,
                s.body,
                s.saved.icons.clone(),
            )
        };
        let crate::host::Screen {
            blocks,
            view_focus,
            popup,
            footers,
            ..
        } = &*screen;
        let popup_key = popup.as_ref().map(|p| &p.key);
        if quit || shell.exit_requested() {
            break;
        }
        // The shell decides which block has the keys (a click, an inner tab).
        let wanted = view_focus
            .as_ref()
            .and_then(|k| views.list.iter().position(|v| &v.key == k))
            .map_or(Target::Shell, Target::View);
        if wanted != target {
            target = wanted;
            shell.set_focused(target == Target::Shell);
            for (i, v) in views.list.iter_mut().enumerate() {
                v.app.set_focused(target == Target::View(i));
            }
        }
        // The clock is read after the deadline, as nsh's own loop does: work that is due "now" gives this
        // instant as its deadline, and against an earlier reading it was never due. Its frame was never
        // drawn, and the loop turned without waiting, twenty thousand passes a second.
        let due = |app: &AppView| {
            app.next_frame_deadline()
                .is_some_and(|d| d <= Instant::now())
        };
        // Only what is on screen is drawn, so only that asks for a frame. A view with no block (a tab's view
        // not shown, a hidden one) is never drawn and keeps its first frame due for ever: counting it redrew
        // the whole screen without rest, most of a core while nobody typed.
        let on_screen = |key: &str| blocks.iter().any(|b| b.key == key);
        // A view is shown while its block is drawn (`desk.self.shown()`); told when that changes.
        for v in &mut views.list {
            v.set_shown(core, on_screen(&v.key));
        }
        let asked: Option<String> = if redraw {
            Some("terminal".to_owned())
        } else if due(&shell) {
            Some("shell".to_owned())
        } else {
            views
                .list
                .iter()
                .find(|v| on_screen(&v.key) && due(&v.app))
                .map(|v| v.key.clone())
        };
        if let Some(who) = asked {
            let started = Instant::now();
            let mut times: Vec<(String, f32)> = Vec::new();
            term.draw(|f| {
                let at = Instant::now();
                shell.render(f, f.area());
                stats.part("shell", at.elapsed());
                times.push(("shell".to_owned(), millis(at.elapsed())));
                // The popup's frame as the shell drew it: put back over what the views under it draw.
                let frame = popup
                    .as_ref()
                    .map(|p| Rect::new(p.x, p.y, p.w, p.h).intersection(f.area()))
                    .filter(|a| !a.is_empty());
                let kept = frame.map(|a| cells(f.buffer_mut(), a));
                let mut draw = |f: &mut ratatui_core::terminal::Frame, b: &crate::host::Block| {
                    if let Some(v) = views.list.iter_mut().find(|v| v.key == b.key) {
                        let area = Rect::new(b.x, b.y, b.w, b.h).intersection(f.area());
                        if !area.is_empty() {
                            let at = Instant::now();
                            v.app.render(f, area);
                            stats.part(&v.key, at.elapsed());
                            times.push((v.key.clone(), millis(at.elapsed())));
                        }
                    }
                };
                for b in blocks.iter().filter(|b| Some(&b.key) != popup_key) {
                    draw(f, b);
                }
                // The popup last, over the body dimmed (no dim without true colour: its frame tells it apart).
                if let (Some(area), Some(kept)) = (frame, kept) {
                    if truecolor {
                        dim(f.buffer_mut(), body, area);
                    }
                    put(f.buffer_mut(), area, kept);
                    for b in blocks.iter().filter(|b| Some(&b.key) == popup_key) {
                        draw(f, b);
                    }
                }
                if truecolor {
                    let at = Instant::now();
                    graphite(f.buffer_mut(), &icons);
                    stats.part("colours", at.elapsed());
                }
            })?;
            redraw = false;
            stats.frame(&who, started.elapsed());
            times.push(("frame".to_owned(), millis(started.elapsed())));
            core.shared.lock().draw_ms.extend(times);
        }
        let wait = [&shell]
            .into_iter()
            .chain(
                views
                    .list
                    .iter()
                    .filter(|v| on_screen(&v.key))
                    .map(|v| &*v.app),
            )
            .filter_map(AppView::next_frame_deadline)
            .min()
            .map_or(Duration::from_millis(16), |d| {
                d.saturating_duration_since(Instant::now())
            })
            .min(Duration::from_millis(16));
        if !event::poll(wait)? {
            continue;
        }
        // Everything that is waiting, before the next frame: a frame per event made a burst of keys or of
        // pointer moves lag by the frames it cost. Of a run of moves only the last one is where the pointer is.
        // A press ends the batch: it may move the keys to another block, which the next pass reads.
        let pressed = |e: &Event| matches!(e, Event::Mouse(m) if matches!(m.kind, MouseEventKind::Down(_) | MouseEventKind::Up(_)));
        let mut batch = vec![event::read()?];
        while batch.len() < 512
            && !batch.last().is_some_and(pressed)
            && event::poll(Duration::ZERO)?
        {
            let next = event::read()?;
            let moved = |e: &Event| matches!(e, Event::Mouse(m) if m.kind == MouseEventKind::Moved);
            if moved(&next) && batch.last().is_some_and(moved) {
                batch.pop();
            }
            batch.push(next);
        }
        stats.events(batch.len());
        for read in batch {
            match read {
                Event::Resize(..) => redraw = true,
                Event::FocusGained => redraw = true,
                Event::FocusLost => {}
                Event::Paste(text) => {
                    if target == Target::Shell && core.shared.lock().keys_to_agent {
                        let text = text.replace("\r\n", "\r").replace('\n', "\r");
                        let _ = core
                            .shell
                            .send("typed", json!({ "text": text, "paste": true }));
                        continue;
                    }
                    send(&mut shell, &mut views, target, Input::Paste(text));
                }
                Event::Mouse(m) => {
                    let input = mouse(m);
                    let inside = |b: &crate::host::Block| {
                        m.column >= b.x && m.column < b.x + b.w && m.row >= b.y && m.row < b.y + b.h
                    };
                    let down = matches!(input.kind, MouseKind::Down(_));
                    if let Some(p) = &popup {
                        // A press outside the popup closes it; nothing under it hears the mouse meanwhile.
                        if !inside(p) {
                            if down {
                                let _ = core.shell.send("popup.close", json!({}));
                            } else if matches!(input.kind, MouseKind::Up(_)) {
                                // The release of the press that opened it: its footer row stayed drawn as pressed.
                                let row = blocks
                                    .iter()
                                    .find(|b| footers.contains(&b.key) && inside(b))
                                    .and_then(|b| views.list.iter().position(|v| v.key == b.key));
                                if let Some(i) = row {
                                    views.list[i].app.handle(Input::Mouse(input));
                                }
                            }
                            continue;
                        }
                        let hit = blocks
                            .iter()
                            .find(|b| b.key == p.key && inside(b))
                            .and_then(|b| views.list.iter().position(|v| v.key == b.key));
                        // Its title row is the shell's (`esc`); the keys stay with the popup.
                        match hit {
                            Some(i) => views.list[i].app.handle(Input::Mouse(input)),
                            None => shell.handle(Input::Mouse(input)),
                        };
                        continue;
                    }
                    // A press on a block gives it the keys; anywhere else, the shell.
                    let hit_block = blocks.iter().find(|b| inside(b));
                    let hit =
                        hit_block.and_then(|b| views.list.iter().position(|v| v.key == b.key));
                    // A footer row hears its press but never takes the keys (decision 0160 §6).
                    let footer = hit_block.is_some_and(|b| footers.contains(&b.key));
                    if down && !footer {
                        let key = hit.map(|i| views.list[i].key.clone());
                        let _ = core.shell.send("view.focus", json!({ "key": key }));
                        core.shared.lock().screen_mut().view_focus = key;
                    }
                    // On the agent's terminal the mouse is the agent's: reported to its
                    // program when it reads the mouse; else only the wheel scrolls back.
                    // Never nsh's (its press there styled the whole terminal).
                    let agent = core.shared.lock().agent_box;
                    if hit.is_none()
                        && let Some(b) = agent.filter(|b| {
                            m.column >= b.x
                                && m.column < b.x + b.w
                                && m.row >= b.y
                                && m.row < b.y + b.h
                        })
                    {
                        let wheel = matches!(
                            m.kind,
                            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                        );
                        if b.mouse {
                            if let Some(text) = mouse_report(&m, b) {
                                let _ = core.shell.send("typed", json!({ "text": text }));
                            }
                        } else if wheel {
                            shell.handle(Input::Mouse(input));
                        }
                        continue;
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
                    let (name, mods) = (key_name(k.code), key_modifiers(k.code, k.modifiers));
                    let is_leader =
                        mods.ctrl == leader.0 && mods.alt == leader.1 && name == leader.2;
                    if pending_leader {
                        pending_leader = false;
                        if !is_leader {
                            let _ = core.shell.send("leader", json!({ "key": name }));
                            continue;
                        }
                        // Twice: the agent gets it, and the key bar leaves "pending".
                        let _ = core.shell.send("leader", json!({ "key": "Escape" }));
                    } else if is_leader {
                        pending_leader = true;
                        let _ = core.shell.send("leader", json!({ "key": null }));
                        continue;
                    }
                    // `esc` closes the popup, whatever has the keys.
                    if popup.is_some() && k.code == KeyCode::Esc {
                        let _ = core.shell.send("popup.close", json!({}));
                        continue;
                    }
                    // The agent has the keys: sent as the program reads them (nsh's
                    // Terminal takes no typing in a terminal backend).
                    if target == Target::Shell
                        && core.shared.lock().keys_to_agent
                        && let Some(text) = key_bytes(k.code, k.modifiers)
                    {
                        let _ = core.shell.send("typed", json!({ "text": text }));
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
    }
    shell.stop();
    for v in &mut views.list {
        v.app.stop();
    }
    Ok(())
}

fn millis(d: Duration) -> f32 {
    d.as_secs_f32() * 1000.0
}

/// The cells of `area`, row by row.
fn cells(buf: &ratatui_core::buffer::Buffer, area: Rect) -> Vec<ratatui_core::buffer::Cell> {
    (area.top()..area.bottom())
        .flat_map(|y| (area.left()..area.right()).map(move |x| buf[(x, y)].clone()))
        .collect()
}

/// `cells` of `area` put back where they were taken.
fn put(buf: &mut ratatui_core::buffer::Buffer, area: Rect, cells: Vec<ratatui_core::buffer::Cell>) {
    let mut it = cells.into_iter();
    for y in area.top()..area.bottom() {
        for x in area.left()..area.right() {
            if let Some(c) = it.next() {
                buf[(x, y)] = c;
            }
        }
    }
}

/// The body behind a popup (rows `body.0` for `body.1`, but `keep`): the boards' `--ink-4` on the page.
fn dim(buf: &mut ratatui_core::buffer::Buffer, body: (u16, u16), keep: Rect) {
    use ratatui_core::style::Color;
    let area = buf.area;
    let bottom = body.0.saturating_add(body.1).min(area.bottom());
    for y in body.0.max(area.top())..bottom {
        for x in area.left()..area.right() {
            let inside =
                x >= keep.left() && x < keep.right() && y >= keep.top() && y < keep.bottom();
            if !inside {
                let c = &mut buf[(x, y)];
                c.fg = Color::Rgb(INK_4[0], INK_4[1], INK_4[2]);
                c.bg = Color::Rgb(PAGE[0], PAGE[1], PAGE[2]);
            }
        }
    }
}

/// What the loop did, a line a second, when `ORRERY_ADE_STATS` names a file: the frames drawn and what
/// asked for each, how long a frame took, the input events read. For finding what makes the ADE slow;
/// nothing is counted without the variable.
struct Stats {
    out: Option<std::fs::File>,
    since: Instant,
    frames: u32,
    spent: Duration,
    worst: Duration,
    events: usize,
    /// Passes of the loop, and how many of them told the shell a new list of views.
    passes: u32,
    lists: u32,
    asked: std::collections::BTreeMap<String, u32>,
    /// The time spent drawing each part: the shell, each view, the colour pass.
    parts: std::collections::BTreeMap<String, Duration>,
    /// What the shell holds (its JS heap in bytes, its live objects, the nodes drawn, the ids kept for them).
    memory: String,
}

impl Stats {
    fn new() -> Self {
        let out = std::env::var_os("ORRERY_ADE_STATS")
            .filter(|path| !path.is_empty())
            .and_then(|path| {
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .ok()
            });
        Self::new_with(out)
    }

    fn frame(&mut self, who: &str, took: Duration) {
        if self.out.is_none() {
            return;
        }
        self.frames += 1;
        self.spent += took;
        self.worst = self.worst.max(took);
        *self.asked.entry(who.to_owned()).or_default() += 1;
        self.line();
    }

    fn part(&mut self, what: &str, took: Duration) {
        if self.out.is_some() {
            *self.parts.entry(what.to_owned()).or_default() += took;
        }
    }

    fn pass(&mut self, new_list: bool) {
        if self.out.is_some() {
            self.passes += 1;
            self.lists += u32::from(new_list);
            self.line();
        }
    }

    fn events(&mut self, read: usize) {
        if self.out.is_some() {
            self.events += read;
            self.line();
        }
    }

    /// Whether the second's line is about to be written: the time to read what costs something to read.
    fn due(&self) -> bool {
        self.out.is_some() && self.since.elapsed() >= Duration::from_millis(900)
    }

    /// One line for the second that ended, then start again.
    fn line(&mut self) {
        use io::Write as _;
        if self.since.elapsed() < Duration::from_secs(1) {
            return;
        }
        let asked: Vec<String> = self
            .asked
            .iter()
            .map(|(who, n)| format!("{who}={n}"))
            .collect();
        let frames = f64::from(self.frames.max(1));
        let mean = self.spent.as_secs_f64() * 1000.0 / frames;
        // Each part's time in a frame, in milliseconds: what is left of `mean_ms` is the terminal's own write.
        let parts: Vec<String> = self
            .parts
            .iter()
            .map(|(what, took)| format!("{what}={:.1}", took.as_secs_f64() * 1000.0 / frames))
            .collect();
        if let Some(out) = &mut self.out {
            let _ = writeln!(
                out,
                "frames={} mean_ms={mean:.1} worst_ms={:.1} events={} passes={} lists={} asked: {} | parts_ms: {} | shell: {}",
                self.frames,
                self.worst.as_secs_f64() * 1000.0,
                self.events,
                self.passes,
                self.lists,
                asked.join(" "),
                parts.join(" "),
                self.memory
            );
        }
        let (out, memory) = (self.out.take(), std::mem::take(&mut self.memory));
        *self = Self::new_with(out);
        // Kept: nsh reads it only after an idle collection, rarer than a second.
        self.memory = memory;
    }

    fn new_with(out: Option<std::fs::File>) -> Self {
        Self {
            out,
            since: Instant::now(),
            frames: 0,
            spent: Duration::ZERO,
            worst: Duration::ZERO,
            events: 0,
            passes: 0,
            lists: 0,
            asked: std::collections::BTreeMap::new(),
            parts: std::collections::BTreeMap::new(),
            memory: String::new(),
        }
    }
}

fn send(shell: &mut AppView, views: &mut Views, target: Target, input: Input) {
    match target {
        Target::View(i) if i < views.list.len() => views.list[i].app.handle(input),
        _ => shell.handle(input),
    };
}

/// The bytes a key sends to a program in a terminal, as xterm encodes them
/// (normal cursor mode: the shell turns arrows into SS3 when the program asked
/// for application cursor keys); `None` for a key that sends nothing.
fn key_bytes(code: KeyCode, m: KeyModifiers) -> Option<String> {
    let mods = key_modifiers(code, m);
    let (ctrl, alt, shift) = (mods.ctrl, mods.alt, mods.shift);
    let param = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
    let csi = |end: char| match param {
        1 => format!("\x1b[{end}"),
        p => format!("\x1b[1;{p}{end}"),
    };
    let tilde = |n: u8| match param {
        1 => format!("\x1b[{n}~"),
        p => format!("\x1b[{n};{p}~"),
    };
    let esc = |s: &str| {
        if alt {
            format!("\x1b{s}")
        } else {
            s.to_owned()
        }
    };
    Some(match code {
        KeyCode::Char(c) if ctrl => {
            let b: u8 = match c {
                'a'..='z' => c as u8 - b'a' + 1,
                'A'..='Z' => c as u8 - b'A' + 1,
                ' ' | '@' | '2' => 0,
                '[' | '3' => 27,
                '\\' | '4' => 28,
                ']' | '5' => 29,
                '^' | '6' => 30,
                '_' | '-' | '7' => 31,
                '?' | '8' => 127,
                _ => return None,
            };
            esc(&char::from(b).to_string())
        }
        KeyCode::Char(c) => esc(&c.to_string()),
        // Shift, Ctrl or Alt with Enter: Meta+Enter, what Claude Code reads as a new line in the prompt.
        KeyCode::Enter if shift || ctrl || alt => "\x1b\r".to_owned(),
        KeyCode::Enter => "\r".to_owned(),
        KeyCode::Tab if shift => "\x1b[Z".to_owned(),
        KeyCode::Tab => esc("\t"),
        KeyCode::BackTab => "\x1b[Z".to_owned(),
        KeyCode::Backspace => esc(if ctrl { "\x08" } else { "\x7f" }),
        KeyCode::Esc => esc("\x1b"),
        KeyCode::Up => csi('A'),
        KeyCode::Down => csi('B'),
        KeyCode::Right => csi('C'),
        KeyCode::Left => csi('D'),
        KeyCode::Home => csi('H'),
        KeyCode::End => csi('F'),
        KeyCode::Insert => tilde(2),
        KeyCode::Delete => tilde(3),
        KeyCode::PageUp => tilde(5),
        KeyCode::PageDown => tilde(6),
        KeyCode::F(n @ 1..=4) => {
            let end = ['P', 'Q', 'R', 'S'][usize::from(n - 1)];
            match param {
                1 => format!("\x1bO{end}"),
                p => format!("\x1b[1;{p}{end}"),
            }
        }
        KeyCode::F(n @ 5..=12) => tilde([15, 17, 18, 19, 20, 21, 23, 24][usize::from(n - 5)]),
        _ => return None,
    })
}

/// A mouse event on the agent's terminal as xterm reports it to a program that
/// asked (SGR `?1006`, else the first encoding); `None` for a move, which only
/// `?1003` reports.
///
/// shortcut: the first encoding is sent as text, right up to column and row 95;
/// past that its bytes are UTF-8 (as `?1005` would send). Upgrade if a CLI
/// without SGR needs wider.
pub(crate) fn mouse_report(m: &event::MouseEvent, b: crate::host::AgentBox) -> Option<String> {
    use event::MouseButton as B;
    let button = |btn: B| match btn {
        B::Left => 0u16,
        B::Middle => 1,
        B::Right => 2,
    };
    let (code, up) = match m.kind {
        MouseEventKind::Down(btn) => (button(btn), false),
        MouseEventKind::Up(btn) => (if b.sgr { button(btn) } else { 3 }, true),
        // A move is a press with 32 added (3: no button), sent only as far as the program asked.
        MouseEventKind::Drag(btn) if b.motion >= 1 => (button(btn) + 32, false),
        MouseEventKind::Moved if b.motion >= 2 => (3 + 32, false),
        MouseEventKind::Drag(_) | MouseEventKind::Moved => return None,
        MouseEventKind::ScrollUp => (64, false),
        MouseEventKind::ScrollDown => (65, false),
        MouseEventKind::ScrollLeft => (66, false),
        MouseEventKind::ScrollRight => (67, false),
    };
    let mods = m.modifiers;
    let code =
        code + if mods.contains(KeyModifiers::SHIFT) {
            4
        } else {
            0
        } + if mods.contains(KeyModifiers::ALT) {
            8
        } else {
            0
        } + if mods.contains(KeyModifiers::CONTROL) {
            16
        } else {
            0
        };
    let (x, y) = (
        m.column.saturating_sub(b.x) + 1,
        m.row.saturating_sub(b.y) + 1,
    );
    if b.sgr {
        return Some(format!(
            "\x1b[<{code};{x};{y}{}",
            if up { 'm' } else { 'M' }
        ));
    }
    let byte = |n: u16| char::from_u32(u32::from(n) + 32);
    Some(format!("\x1b[M{}{}{}", byte(code)?, byte(x)?, byte(y)?))
}

/// A key's modifiers as nsh should see them. AltGr (French, German, Spanish and
/// other layouts: `@ # ~ { } [ ] | \ €`) reaches a terminal as Ctrl+Alt with the
/// character it typed; nsh would read that as a shortcut and drop the text. A
/// Ctrl+Alt key whose character is not an ASCII letter or digit is that text.
fn key_modifiers(code: KeyCode, m: KeyModifiers) -> Modifiers {
    let mut mods = modifiers(m);
    if let KeyCode::Char(c) = code
        && mods.ctrl
        && mods.alt
        && !c.is_ascii_alphanumeric()
        && !c.is_control()
    {
        mods.ctrl = false;
        mods.alt = false;
    }
    mods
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

    /// Decision 0162 §5: a launcher's glyph that nsh drew in an accent takes the launcher's own colour; the
    /// same glyph in the ink or dimmed (its folder is gone) keeps that, and another glyph keeps the theme's.
    #[test]
    fn a_launcher_s_glyph_takes_its_brand_s_colour() {
        use ratatui_core::{buffer::Buffer, style::Color};
        let mut buf = Buffer::empty(Rect::new(0, 0, 4, 1));
        for x in 0..3 {
            buf[(x, 0)].set_symbol("✻");
        }
        buf[(0, 0)].fg = Color::Yellow; // Claude's orange, as nsh draws it
        buf[(1, 0)].fg = Color::Reset;
        buf[(2, 0)].fg = Color::Rgb(0x68, 0x69, 0x6b);
        buf[(3, 0)].set_symbol("◆");
        buf[(3, 0)].fg = Color::Yellow;
        graphite(&mut buf, &[("✻".to_owned(), [0xd9, 0x77, 0x57])]);
        assert_eq!(buf[(0, 0)].fg, Color::Rgb(0xd9, 0x77, 0x57));
        assert_eq!(buf[(1, 0)].fg, Color::Rgb(0xde, 0xe0, 0xe2));
        assert_eq!(buf[(2, 0)].fg, Color::Rgb(0x68, 0x69, 0x6b));
        assert_eq!(buf[(3, 0)].fg, Color::Rgb(0xd9, 0xa4, 0x41));
    }

    /// The true-colour pass: the page and the ink for the terminal's defaults, the design system's colour
    /// for each ANSI accent, the solid primary for nsh's tint of it; a program's own RGB is left alone.
    #[test]
    fn the_last_pass_draws_the_boards_graphite() {
        use ratatui_core::{buffer::Buffer, style::Color};
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 1));
        buf[(1, 0)].fg = Color::Magenta;
        // nsh's two fades of the ink (secondary, faint) are the boards' `--ink-3` and `--ink-4`.
        buf[(4, 0)].fg = Color::Rgb(0x76, 0x77, 0x79);
        let [r, g, b] = fade(FAINT_SHARE);
        buf[(5, 0)].fg = Color::Rgb(r, g, b);
        buf[(2, 0)].bg = Color::Rgb(58, 49, 74); // nsh's band for a primary button on the title bar
        buf[(3, 0)].fg = Color::Rgb(1, 2, 3);
        graphite(&mut buf, &[]);
        assert_eq!(
            (buf[(0, 0)].fg, buf[(0, 0)].bg),
            (Color::Rgb(0xde, 0xe0, 0xe2), Color::Rgb(0x0d, 0x0e, 0x10))
        );
        assert_eq!(buf[(1, 0)].fg, Color::Rgb(0xc3, 0x9a, 0xfc));
        assert_eq!(
            (buf[(2, 0)].bg, buf[(2, 0)].fg),
            (Color::Rgb(0xb0, 0x82, 0xf7), Color::Rgb(0x0d, 0x0d, 0x0f))
        );
        assert_eq!(buf[(3, 0)].fg, Color::Rgb(1, 2, 3));
        assert_eq!(fade(MUTED_SHARE), [0x76, 0x77, 0x79]);
        assert_eq!(buf[(4, 0)].fg, Color::Rgb(0x8a, 0x8b, 0x8c));
        assert_eq!(buf[(5, 0)].fg, Color::Rgb(0x68, 0x69, 0x6b));
        assert_eq!(
            board_fill([28, 29, 31]),
            None,
            "the bar's own gray is no fill of the shell's"
        );
        // A tint: a fifth of `--sem-add` over the page is the boards' `bgOk`, over the bar its `bgOkP`.
        assert_eq!(board_fill([28, 51, 40]), Some(([0x19, 0x2c, 0x24], None)));
        assert_eq!(board_fill([40, 63, 52]), Some(([0x26, 0x39, 0x31], None)));
        // An opaque box takes half of its hue: the same tint.
        assert_eq!(board_fill([50, 108, 77]), Some(([0x19, 0x2c, 0x24], None)));
    }

    /// AltGr text (`@` on a French layout) arrives as Ctrl+Alt: it is typed, not
    /// a shortcut; Ctrl+Alt+letter and Ctrl+Space stay what they are.
    /// What the agent receives for the keys a person types (xterm's encoding).
    #[test]
    fn keys_reach_the_agent_as_xterm_sends_them() {
        let none = KeyModifiers::NONE;
        let ctrl = KeyModifiers::CONTROL;
        let k = key_bytes;
        assert_eq!(k(KeyCode::Char('a'), none).as_deref(), Some("a"));
        assert_eq!(
            k(KeyCode::Char('A'), KeyModifiers::SHIFT).as_deref(),
            Some("A")
        );
        assert_eq!(k(KeyCode::Char('c'), ctrl).as_deref(), Some("\x03"));
        assert_eq!(
            k(KeyCode::Char(' '), ctrl).as_deref(),
            Some("\0"),
            "the leader twice"
        );
        assert_eq!(
            k(KeyCode::Char('b'), KeyModifiers::ALT).as_deref(),
            Some("\x1bb")
        );
        assert_eq!(
            k(KeyCode::Char('@'), ctrl | KeyModifiers::ALT).as_deref(),
            Some("@"),
            "AltGr"
        );
        assert_eq!(k(KeyCode::Enter, none).as_deref(), Some("\r"));
        for m in [KeyModifiers::SHIFT, ctrl, KeyModifiers::ALT] {
            assert_eq!(
                k(KeyCode::Enter, m).as_deref(),
                Some("\x1b\r"),
                "{m:?}+enter"
            );
        }
        assert_eq!(k(KeyCode::Backspace, none).as_deref(), Some("\x7f"));
        assert_eq!(k(KeyCode::Esc, none).as_deref(), Some("\x1b"));
        assert_eq!(
            k(KeyCode::Tab, KeyModifiers::SHIFT).as_deref(),
            Some("\x1b[Z")
        );
        assert_eq!(
            k(KeyCode::BackTab, KeyModifiers::SHIFT).as_deref(),
            Some("\x1b[Z")
        );
        assert_eq!(k(KeyCode::Up, none).as_deref(), Some("\x1b[A"));
        assert_eq!(k(KeyCode::Left, ctrl).as_deref(), Some("\x1b[1;5D"));
        assert_eq!(k(KeyCode::Delete, none).as_deref(), Some("\x1b[3~"));
        assert_eq!(k(KeyCode::F(1), none).as_deref(), Some("\x1bOP"));
        assert_eq!(k(KeyCode::F(12), none).as_deref(), Some("\x1b[24~"));
        assert_eq!(k(KeyCode::CapsLock, none), None);
    }

    /// Shift with an arrow, Home or End reaches a shell as xterm's CSI 1;2
    /// (PSReadLine's and zle's selection keys), never as the plain key.
    #[test]
    fn shift_arrows_home_and_end_reach_the_shell_as_csi_1_2() {
        let shift = KeyModifiers::SHIFT;
        for (code, bytes) in [
            (KeyCode::Up, "\x1b[1;2A"),
            (KeyCode::Down, "\x1b[1;2B"),
            (KeyCode::Right, "\x1b[1;2C"),
            (KeyCode::Left, "\x1b[1;2D"),
            (KeyCode::Home, "\x1b[1;2H"),
            (KeyCode::End, "\x1b[1;2F"),
        ] {
            assert_eq!(
                key_bytes(code, shift).as_deref(),
                Some(bytes),
                "shift+{code:?}"
            );
        }
        assert_eq!(
            key_bytes(KeyCode::Left, shift | KeyModifiers::CONTROL).as_deref(),
            Some("\x1b[1;6D")
        );
    }

    /// A click on the agent reaches its program in the encoding it asked for,
    /// at the cell under the pointer inside the agent's terminal.
    #[test]
    fn clicks_reach_the_agent_as_xterm_reports_them() {
        let at = |kind, column, row| event::MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        };
        let b = crate::host::AgentBox {
            x: 30,
            y: 3,
            w: 60,
            h: 20,
            mouse: true,
            sgr: true,
            motion: 0,
        };
        let left = event::MouseButton::Left;
        assert_eq!(
            mouse_report(&at(MouseEventKind::Down(left), 30, 3), b).as_deref(),
            Some("\x1b[<0;1;1M")
        );
        assert_eq!(
            mouse_report(&at(MouseEventKind::Up(left), 34, 5), b).as_deref(),
            Some("\x1b[<0;5;3m")
        );
        assert_eq!(
            mouse_report(&at(MouseEventKind::ScrollDown, 31, 4), b).as_deref(),
            Some("\x1b[<65;2;2M")
        );
        // Moves only as far as the program asked: none, with a button held (`?1002`), all (`?1003`).
        assert_eq!(mouse_report(&at(MouseEventKind::Moved, 31, 4), b), None);
        assert_eq!(
            mouse_report(&at(MouseEventKind::Drag(left), 31, 4), b),
            None
        );
        let held = crate::host::AgentBox { motion: 1, ..b };
        assert_eq!(
            mouse_report(&at(MouseEventKind::Drag(left), 31, 4), held).as_deref(),
            Some("[<32;2;2M")
        );
        assert_eq!(mouse_report(&at(MouseEventKind::Moved, 31, 4), held), None);
        let any = crate::host::AgentBox { motion: 2, ..b };
        assert_eq!(
            mouse_report(&at(MouseEventKind::Moved, 31, 4), any).as_deref(),
            Some("[<35;2;2M")
        );
        let x10 = crate::host::AgentBox { sgr: false, ..b };
        assert_eq!(
            mouse_report(&at(MouseEventKind::Down(left), 30, 3), x10).as_deref(),
            Some("\x1b[M !!")
        );
        assert_eq!(
            mouse_report(&at(MouseEventKind::Up(left), 30, 3), x10).as_deref(),
            Some("\x1b[M#!!")
        );
    }

    /// Behind a popup the body dims (`--ink-4` on the page); the popup, and the rows outside the body, do not.
    #[test]
    fn a_popup_dims_the_body_behind_it_only() {
        use ratatui_core::{buffer::Buffer, style::Color};
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 5));
        buf[(0, 1)].fg = Color::Rgb(1, 2, 3);
        buf[(2, 2)].fg = Color::Rgb(1, 2, 3);
        buf[(0, 4)].fg = Color::Rgb(1, 2, 3);
        dim(&mut buf, (1, 3), Rect::new(2, 2, 2, 1));
        assert_eq!(buf[(0, 1)].fg, Color::Rgb(0x68, 0x69, 0x6b));
        assert_eq!(buf[(0, 1)].bg, Color::Rgb(0x0d, 0x0e, 0x10));
        assert_eq!(buf[(2, 2)].fg, Color::Rgb(1, 2, 3), "inside the popup");
        assert_eq!(buf[(0, 4)].fg, Color::Rgb(1, 2, 3), "under the body");
    }

    #[test]
    fn altgr_characters_are_text() {
        let ca = KeyModifiers::CONTROL | KeyModifiers::ALT;
        for c in ['@', '#', '~', '{', '}', '[', ']', '|', '\\', '€'] {
            let m = key_modifiers(KeyCode::Char(c), ca);
            assert!(!m.ctrl && !m.alt, "{c} is text");
        }
        let m = key_modifiers(KeyCode::Char('t'), ca);
        assert!(m.ctrl && m.alt, "ctrl+alt+t stays a shortcut");
        let m = key_modifiers(KeyCode::Char(' '), KeyModifiers::CONTROL);
        assert!(m.ctrl, "ctrl+space, the leader, is untouched");
        let m = key_modifiers(KeyCode::Char('@'), KeyModifiers::SHIFT);
        assert!(m.shift && !m.ctrl, "a plain shifted @ is unchanged");
    }

    #[test]
    fn no_color_wins_over_everything() {
        let env = |k: &str| match k {
            "NO_COLOR" => Some("1".to_owned()),
            "COLORTERM" => Some("truecolor".to_owned()),
            _ => None,
        };
        assert_eq!(capabilities(env).colors, ColorDepth::Monochrome);
        // Nothing said: a Windows console is true colour (it claims nothing when opened from a shortcut);
        // elsewhere the 16 colours every terminal has.
        let plain = |_: &str| None;
        let unsaid = if cfg!(windows) {
            ColorDepth::TrueColor
        } else {
            ColorDepth::Ansi16
        };
        assert_eq!(capabilities(plain).colors, unsaid);
        let sixteen = |k: &str| (k == "NSH_TUI_COLORS").then(|| "16".to_owned());
        assert_eq!(
            capabilities(sixteen).colors,
            ColorDepth::Ansi16,
            "the override stands on Windows too"
        );
    }
}
