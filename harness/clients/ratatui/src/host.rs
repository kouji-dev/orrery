//! This renderer, as a contribution.
//!
//! # Why the loops live here
//!
//! They used to live in the binary: one in `interactive`, one in `attach`, one
//! in `replay`, each opening a terminal, driving an [`App`] and printing the
//! headless fallback by hand. That is what made the composition root link
//! `ratatui` — and it meant a third-party renderer could never be reached the
//! way this one was, because reaching this one was three hand-written
//! functions rather than a trait.
//!
//! So the loops are here, behind [`orrery_client_host::Renderer`]. The host
//! hands over frames and a control channel and learns nothing about terminals.
//!
//! # One renderer, three situations
//!
//! - **A terminal, with a person at it.** Raw mode, keys, the live region
//!   redrawn at a frame budget. An interactive session.
//! - **A terminal, watching.** Raw mode and scrollback, no keyboard: `attach`
//!   and `replay` must not take `^C` away from the shell for a session they
//!   cannot submit to.
//! - **No terminal.** Draw into a buffer and print what the TUI would have
//!   shown, so a piped `attach` and a CI log still see the turn.
//!
//! Which one is decided by [`RenderCtx`], not by the caller picking a function.

use std::io::Write;
use std::sync::Arc;

use async_trait::async_trait;
use orrery_client_host::{Control, Frames, RenderCtx, RenderError, Renderer, RendererFactory};
use orrery_platform::{Os, Terminal};

use crate::app::App;
use crate::event::Outgoing;
use crate::scrollback::HeadlessScrollback;
use crate::terminal;

/// The entry its package's manifest names: what `orrery.toml`'s
/// `[[provides.clients]] entry` looks the linked renderer up by.
pub const ENTRY: &str = "ratatui";

/// This client's package: the `orrery.toml` that installs it (plan 36 task 6).
/// `orrery` writes it into the user layer on first run and on `orrery install
/// ratatui`; nothing else about the client is registered by hand.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// How wide to draw when there is no terminal to ask.
const HEADLESS_WIDTH: u16 = 80;

/// The renderer the package's `entry` names, for the host to link.
#[must_use]
pub fn factory() -> Arc<dyn RendererFactory> {
    Arc::new(Factory)
}

/// Opens the TUI, or its headless twin when there is no terminal.
#[derive(Clone, Copy, Debug, Default)]
pub struct Factory;

impl RendererFactory for Factory {
    fn open(&self, ctx: RenderCtx) -> Result<Box<dyn Renderer>, RenderError> {
        let access = Access::from_env(|k| std::env::var(k).ok());
        // Only ever turned on: a renderer opened in a test never writes the process-wide flag.
        if access.reduced_motion {
            crate::marks::set_reduced(true);
        }
        if ctx.tty {
            // `setup` installs the panic hook, so a widget that panics cannot
            // leave somebody's shell in raw mode. A terminal that refuses is
            // not an error: it is the cue to draw into a buffer instead, which
            // is what a piped session has always done.
            // A person at the keyboard gets the whole screen, the layout the
            // host declares (decision 0002); somebody watching keeps the
            // primary screen and its scrollback, and so does a screen reader:
            // what settled stays in scrollback to be read.
            let opened = if ctx.interactive && !access.screen_reader {
                terminal::setup_fullscreen()
            } else {
                terminal::setup()
            };
            if let Ok(terminal) = opened {
                // Before the key reader exists: the replies are for us.
                if ctx.interactive {
                    terminal::probe_graphics();
                }
                let width = terminal.size().map_or(HEADLESS_WIDTH, |s| s.width);
                let app = if ctx.interactive {
                    App::new(width)
                        .with_conn(ctx.conn)
                        .with_theme_kind(detect_theme())
                        .with_theme_named(
                            std::env::var("ORRERY_THEME").is_ok_and(|v| !v.is_empty()),
                        )
                } else {
                    App::new(width).inline_only()
                };
                let mut app = app
                    .with_reduced_motion(access.reduced_motion)
                    .with_screen_reader(access.screen_reader);
                if ctx.interactive {
                    app.composer_mut()
                        .keep_history_in(crate::composer::history_dir());
                }
                return Ok(Box::new(Tui {
                    terminal,
                    app,
                    width,
                    interactive: ctx.interactive,
                    _guard: terminal::guard(),
                }));
            }
        }
        Ok(Box::new(Headless {
            app: App::new(HEADLESS_WIDTH).inline_only(),
            sink: HeadlessScrollback::new(HEADLESS_WIDTH),
        }))
    }
}

/// Motion and screen-reader settings. The host writes `[ui] motion` and `[ui] screenReader`
/// into these variables (decision 0003), so the key wins over the shell's value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Access {
    /// `ORRERY_REDUCED_MOTION=1`, or implied by the screen reader.
    pub reduced_motion: bool,
    /// `ORRERY_SCREEN_READER=1`.
    pub screen_reader: bool,
}

impl Access {
    /// Read from the environment `var` looks in: `1`, `true`, `yes` or `on` turn one on.
    #[must_use]
    pub fn from_env(var: impl Fn(&str) -> Option<String>) -> Self {
        let on = |k: &str| {
            var(k).is_some_and(|v| {
                matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "on"
                )
            })
        };
        let screen_reader = on("ORRERY_SCREEN_READER");
        Self {
            reduced_motion: screen_reader || on("ORRERY_REDUCED_MOTION"),
            screen_reader,
        }
    }
}

/// The palette this terminal gets (decision 0007): `ORRERY_THEME` when set;
/// mono under `NO_COLOR` or `TERM=dumb`; the design's truecolor graphite
/// where the terminal says it has truecolor; its own sixteen colours
/// otherwise.
#[must_use]
pub fn detect_theme() -> crate::paint::ThemeKind {
    use crate::paint::ThemeKind;
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    if let Some(named) = var("ORRERY_THEME").and_then(|t| ThemeKind::named(&t)) {
        return named;
    }
    if var("NO_COLOR").is_some() || var("TERM").as_deref() == Some("dumb") {
        return ThemeKind::Mono;
    }
    let truecolor = var("COLORTERM").is_some_and(|c| c == "truecolor" || c == "24bit")
        || var("WT_SESSION").is_some()
        || var("TERM_PROGRAM").is_some()
        || <Os as Terminal>::TRUECOLOR_DEFAULT;
    if truecolor {
        ThemeKind::Graphite
    } else {
        ThemeKind::Ansi16
    }
}

/// The TUI on a real terminal.
struct Tui {
    terminal: ratatui::Terminal<ratatui::backend::CrosstermBackend<std::io::Stdout>>,
    app: App,
    width: u16,
    interactive: bool,
    /// Restores raw mode on the way out, panic or not.
    _guard: crate::RestoreGuard<fn()>,
}

impl Tui {
    /// Settled turns into the terminal's own scrollback.
    fn flush(&mut self) -> Result<(), RenderError> {
        let mut sink = terminal::TerminalScrollback::new(&mut self.terminal, self.width);
        self.app.flush_scrollback(&mut sink)?;
        Ok(())
    }
}

#[async_trait]
impl Renderer for Tui {
    async fn render(
        &mut self,
        frames: &mut dyn Frames,
        control: &dyn Control,
    ) -> Result<(), RenderError> {
        let outcome = if self.interactive {
            self.converse(frames, control).await
        } else {
            self.watch(frames).await
        };
        // Everything settled is in scrollback already; what is left in the
        // live region is chrome, and leaving it would sit under whatever
        // prints next.
        let _ = self.terminal.clear();
        terminal::restore();
        // Back on the normal screen: what the session came to, so it stays in
        // scrollback once the alternate screen is gone (element L2·35).
        if self.interactive
            && let Some(lines) = self.app.exit_summary(usize::from(self.width.max(20)))
        {
            let paint = crate::paint::Paint::new(self.app.theme_kind(), 0);
            let mut out = std::io::stdout();
            // From the first column, whatever the normal screen left the
            // cursor on.
            let _ = std::io::Write::write_all(&mut out, b"\r");
            for l in &lines {
                let _ = std::io::Write::write_all(
                    &mut out,
                    format!("{}\r\n", crate::paint::ansi(&paint, l)).as_bytes(),
                );
            }
            let _ = std::io::Write::flush(&mut out);
        }
        outcome
    }
}

impl Tui {
    /// A person at the keyboard: frames in, intents out.
    // `next = None` below is read by nobody and is not dead: it ends the borrow
    // of `frames` so the next read can take it.
    #[allow(unused_assignments)]
    async fn converse(
        &mut self,
        frames: &mut dyn Frames,
        control: &dyn Control,
    ) -> Result<(), RenderError> {
        let mut keys = key_reader();
        // The clock the spinner and the consent countdown run on. A tick only
        // redraws when something on screen moved.
        let mut tick = tokio::time::interval(std::time::Duration::from_millis(50));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        // **One** pending read of the frames, kept across iterations. A fresh
        // `next_batch()` per `select!` is dropped whenever the tick or a key
        // wins, and a source that coalesces a burst drops the frames it had
        // already taken with it: a run's `RUN_STARTED` went missing that way,
        // and the question it put up took no keys.
        let mut next = Some(frames.next_batch());
        // The context API's `watch`, the same call an extension makes
        // (decision 0016): the theme extension's `current`. Refused when no
        // theme extension is declared, which means there is none to follow.
        let mut watches = orrery_client_host::Watches::default();
        let theme: Arc<std::sync::Mutex<Option<Option<String>>>> = Arc::default();
        let heard = theme.clone();
        let _theme_watch = watches
            .watch(control, "theme", "current", move |v| {
                *heard.lock().expect("theme") = Some(v.as_str().map(str::to_owned));
            })
            .ok();
        let follow = |app: &mut crate::app::App| {
            if let Some(now) = theme.lock().expect("theme").take() {
                app.follow_ext_theme(now);
            }
        };
        follow(&mut self.app);
        loop {
            let mut ended = None;
            let mut inputs = Vec::new();
            // Input first: a key or a wheel notch never waits behind a frame
            // or a tick.
            tokio::select! {
                biased;
                input = keys.recv() => {
                    let Some(input) = input else { break };
                    inputs.push(input);
                    // Everything already waiting goes into this one frame: a
                    // flick of the wheel is thirty events and must cost one
                    // draw, not thirty.
                    while let Ok(more) = keys.try_recv() {
                        inputs.push(more);
                    }
                }
                _ = tick.tick() => {
                    for out in self.app.advance(50) {
                        send(control, out);
                    }
                    if !self.app.is_dirty() {
                        continue;
                    }
                }
                batch = next.as_mut().expect("a read is always pending") => {
                    ended = Some(batch);
                }
            }
            let mut exit = false;
            let mut rows = 0i32;
            for input in inputs {
                let outs = match input {
                    Input::Scroll(n) => {
                        rows += n;
                        Vec::new()
                    }
                    Input::Click(col, row) => self.app.click_at(col, row),
                    Input::Drag(col, row) => {
                        self.app.drag(col, row);
                        Vec::new()
                    }
                    Input::Release => {
                        self.app.release();
                        Vec::new()
                    }
                    Input::Focus(on) => {
                        self.app.focus(on);
                        Vec::new()
                    }
                    // An idle screen is redrawn at the new size, not at the next frame.
                    Input::Resize(width) => {
                        self.width = width;
                        self.app.resize(width);
                        Vec::new()
                    }
                    Input::Key(key) => {
                        if rows != 0 {
                            self.app.scroll_by(std::mem::take(&mut rows));
                        }
                        self.app.key(key)
                    }
                    // Bracketed paste arrives whole. Dropping it is how a
                    // pasted API key never reached the form asking for it.
                    Input::Paste(text) => {
                        self.app.paste(&text);
                        Vec::new()
                    }
                };
                for out in outs {
                    if matches!(out, Outgoing::Exit) {
                        exit = true;
                    } else {
                        send(control, out);
                    }
                }
                if exit {
                    break;
                }
            }
            if rows != 0 {
                self.app.scroll_by(rows);
            }
            if exit {
                // ^D, `/quit` (decision 0028): leaving is not cancelling.
                // Nothing is stopped from here; the host closes what runs,
                // waits for it to settle, and a continued session carries it
                // on.
                watches.unwatch_all(control);
                self.flush()?;
                return Ok(());
            }
            if let Some(batch) = ended {
                // The read finished: take what it brought, then start the next.
                next = None;
                if batch.is_empty() {
                    break;
                }
                for frame in &batch {
                    if let orrery_agui::AguiEvent::Custom { name, value } = &frame.event {
                        watches.dispatch(name, value);
                    }
                    for out in self.app.apply(frame) {
                        send(control, out);
                    }
                }
                follow(&mut self.app);
                next = Some(frames.next_batch());
            }
            for effect in self.app.take_effects() {
                effect_out(&effect);
            }
            if !self.app.is_dirty() {
                continue;
            }
            self.flush()?;
            // Paper is the terminal's own background too (decision 0017).
            terminal::follow_palette(self.app.theme_kind());
            let app = &mut self.app;
            // Where typing goes (decision 0004): the terminal's own cursor,
            // a steady block (0018), after what is typed, shown only once the
            // frame is written (0033 §3). No caret hides it, which is right
            // while the keys answer a list.
            terminal::draw_frame(&mut self.terminal, |buf| {
                app.draw(buf);
                app.caret()
            })?;
        }
        watches.unwatch_all(control);
        self.flush()?;
        Ok(())
    }

    /// Watching a session somebody else is driving. No keyboard.
    async fn watch(&mut self, frames: &mut dyn Frames) -> Result<(), RenderError> {
        loop {
            let batch = frames.next_batch().await;
            if batch.is_empty() {
                break;
            }
            for frame in &batch {
                self.app.apply(frame);
            }
            for effect in self.app.take_effects() {
                effect_out(&effect);
            }
            self.flush()?;
        }
        self.flush()
    }
}

/// No terminal: draw into a buffer and print what the TUI would have shown.
struct Headless {
    app: App,
    sink: HeadlessScrollback,
}

#[async_trait]
impl Renderer for Headless {
    async fn render(
        &mut self,
        frames: &mut dyn Frames,
        _control: &dyn Control,
    ) -> Result<(), RenderError> {
        loop {
            let batch = frames.next_batch().await;
            if batch.is_empty() {
                break;
            }
            for frame in &batch {
                self.app.apply(frame);
            }
            self.app.flush_scrollback(&mut self.sink)?;
        }
        self.app.flush_scrollback(&mut self.sink)?;

        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        for line in &self.sink.lines {
            writeln!(out, "{line}")?;
        }
        out.flush()?;
        Ok(())
    }
}

/// One [`Outgoing`] onto the host's control channel.
///
/// `Exit` never arrives here: it ends the loop rather than reaching the kernel,
/// because "I am done looking at this" is not something to ask a kernel for.
fn send(control: &dyn Control, out: Outgoing) {
    match out {
        Outgoing::Submit(text) => control.submit(text),
        Outgoing::Cancel => control.cancel(),
        Outgoing::Consent { prompt, answer } => control.consent(&prompt, answer),
        Outgoing::Intent { surface, value } => control.intent(&surface, value),
        Outgoing::UiIntent {
            node,
            action,
            value,
        } => control.ui_intent(&node, &action, value),
        Outgoing::Command { name, args } => control.command(&name, args),
        Outgoing::Reattach { since } => control.reattach(since),
        Outgoing::Exit => {}
    }
}

/// What the keyboard produced.
enum Input {
    /// One key.
    Key(crossterm::event::KeyEvent),
    /// A pasted block, whole.
    Paste(String),
    /// The wheel: rows up (positive) or down.
    Scroll(i32),
    /// A left click, at a column and row: it opens or folds a block, or
    /// grabs the scrollbar.
    Click(u16, u16),
    /// The left button moved while held: a drag on the scrollbar.
    Drag(u16, u16),
    /// The left button came up.
    Release,
    /// The window gained (`true`) or lost focus.
    Focus(bool),
    /// The terminal is now this many columns wide.
    Resize(u16),
}

/// Do what the app asked of the terminal: the clipboard (OSC 52), the
/// window title (OSC 0), the bell, a notification (OSC 9), its state (OSC 7501).
/// A terminal that
/// does not know a sequence ignores it.
fn effect_out(effect: &crate::app::Effect) {
    use std::io::Write;
    let mut out = std::io::stdout();
    let _ = out.write_all(effect_seq(effect).as_bytes());
    let _ = out.flush();
}

/// The bytes [`effect_out`] writes for `effect`.
fn effect_seq(effect: &crate::app::Effect) -> String {
    match effect {
        crate::app::Effect::Copy(text) => format!("\x1b]52;c;{}\x07", base64(text.as_bytes())),
        // A title or a notification is text from a session: nothing in it may end the sequence.
        crate::app::Effect::Title(t) => format!("\x1b]0;{}\x07", orrery_cells::printable_str(t)),
        crate::app::Effect::Bell => "\x07".to_owned(),
        crate::app::Effect::Notify(body) => {
            format!("\x1b]9;{}\x07", orrery_cells::printable_str(body))
        }
        crate::app::Effect::Status(record) => format!("\x1b]7501;{record}\x07"),
    }
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                o.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                o.push('=');
            }
        }
    }
    o
}

/// Keys and pastes, off the blocking reader `crossterm` gives and onto the loop.
fn key_reader() -> tokio::sync::mpsc::UnboundedReceiver<Input> {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<Input>();
    std::thread::spawn(move || {
        loop {
            // Polled, and stopped as soon as nobody is listening. A reader
            // blocked in `read` outlives the renderer that started it and
            // swallows the next key: the trust prompt's reader took the first
            // keystroke of the session that opened after it.
            if tx.is_closed() {
                return;
            }
            match crossterm::event::poll(std::time::Duration::from_millis(50)) {
                Ok(true) => {}
                Ok(false) => continue,
                Err(_) => return,
            }
            let Ok(event) = crossterm::event::read() else {
                return;
            };
            let input = match event {
                // Windows reports a press and a release for every key; only the
                // press is a keystroke.
                crossterm::event::Event::Key(key)
                    if key.kind != crossterm::event::KeyEventKind::Release =>
                {
                    Input::Key(without_caps_lock(key))
                }
                crossterm::event::Event::Paste(text) => Input::Paste(text),
                crossterm::event::Event::FocusGained => Input::Focus(true),
                crossterm::event::Event::FocusLost => Input::Focus(false),
                crossterm::event::Event::Resize(width, _) => Input::Resize(width),
                crossterm::event::Event::Mouse(mouse) => match mouse.kind {
                    crossterm::event::MouseEventKind::ScrollUp => Input::Scroll(3),
                    crossterm::event::MouseEventKind::ScrollDown => Input::Scroll(-3),
                    crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left) => {
                        Input::Click(mouse.column, mouse.row)
                    }
                    crossterm::event::MouseEventKind::Drag(crossterm::event::MouseButton::Left) => {
                        Input::Drag(mouse.column, mouse.row)
                    }
                    crossterm::event::MouseEventKind::Up(crossterm::event::MouseButton::Left) => {
                        Input::Release
                    }
                    _ => continue,
                },
                _ => continue,
            };
            if tx.send(input).is_err() {
                return;
            }
        }
    });
    rx
}

/// Caps Lock must not change a chord. On Windows crossterm reports Ctrl+C under Caps Lock as
/// `Char('C')`; every binding matches the lowercase letter, so it would type a C instead of
/// stopping the agent. Shift, or Alt (AltGr is Ctrl+Alt), means another key: left as it came.
fn without_caps_lock(mut key: crossterm::event::KeyEvent) -> crossterm::event::KeyEvent {
    use crossterm::event::{KeyCode, KeyModifiers};
    if let KeyCode::Char(c) = key.code
        && key.modifiers.contains(KeyModifiers::CONTROL)
        && !key
            .modifiers
            .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT)
    {
        key.code = KeyCode::Char(c.to_ascii_lowercase());
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use orrery_client_host::NoControl;

    /// Audit #5: a title or a notification can never end its sequence and start another.
    #[test]
    fn a_title_or_a_notification_cannot_carry_an_escape() {
        let evil = "build ok\x07\x1b]52;c;cm0gLXJmIH4=\x07";
        for effect in [
            crate::app::Effect::Title(evil.into()),
            crate::app::Effect::Notify(evil.into()),
        ] {
            let seq = effect_seq(&effect);
            assert_eq!(seq.matches('\x1b').count(), 1, "{seq:?}");
            assert_eq!(seq.matches('\x07').count(), 1, "{seq:?}");
            assert!(seq.contains("build ok\u{FFFD}\u{FFFD}]52;c;"), "{seq:?}");
        }
    }

    /// Audit #5: what a model, a tool or a feed prints reaches the cells as marks, never as
    /// orders; a tab is a space.
    #[test]
    fn drawn_text_never_hands_the_terminal_a_control_character() {
        let paint = crate::paint::Paint::new(crate::paint::ThemeKind::Mono, 0);
        let line = vec![orrery_cells::t("a\x1b[2J\tb\u{9b}c\x07", "")];
        let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 20, 1));
        paint.row(&line, 0, 0, 20, &mut buf);
        let drawn: String = (0..20).map(|x| buf[(x, 0)].symbol().to_owned()).collect();
        assert!(!drawn.chars().any(char::is_control), "{drawn:?}");
        assert!(
            drawn.starts_with("a\u{FFFD}[2J b\u{FFFD}c\u{FFFD}"),
            "{drawn:?}"
        );
        let ansi = crate::paint::ansi(&paint, &line);
        assert!(
            !ansi.contains("\x1b[2J") && !ansi.contains('\x07') && ansi.contains("b\u{FFFD}c"),
            "{ansi:?}"
        );
    }

    /// Audit item 105: the variables the host writes from `[ui] motion` and `[ui] screenReader`.
    #[test]
    fn the_screen_reader_implies_reduced_motion_and_unset_is_full_motion() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            Access::from_env(move |k| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| (*v).to_owned())
            })
        };
        assert_eq!(env(&[]), Access::default());
        assert_eq!(env(&[("ORRERY_REDUCED_MOTION", "0")]), Access::default());
        assert!(env(&[("ORRERY_REDUCED_MOTION", "1")]).reduced_motion);
        let reader = env(&[
            ("ORRERY_SCREEN_READER", "true"),
            ("ORRERY_REDUCED_MOTION", "0"),
        ]);
        assert!(reader.screen_reader && reader.reduced_motion);
    }

    #[test]
    fn caps_lock_does_not_change_a_chord() {
        let key = |c, m| without_caps_lock(KeyEvent::new(KeyCode::Char(c), m)).code;
        assert_eq!(key('C', KeyModifiers::CONTROL), KeyCode::Char('c'));
        assert_eq!(key('K', KeyModifiers::CONTROL), KeyCode::Char('k'));
        // Typing is still typing, and a chord with Shift or AltGr is another key.
        assert_eq!(key('C', KeyModifiers::NONE), KeyCode::Char('C'));
        assert_eq!(key('C', KeyModifiers::SHIFT), KeyCode::Char('C'));
        assert_eq!(
            key('C', KeyModifiers::CONTROL | KeyModifiers::SHIFT),
            KeyCode::Char('C')
        );
        assert_eq!(
            key('Ä', KeyModifiers::CONTROL | KeyModifiers::ALT),
            KeyCode::Char('Ä')
        );
    }

    /// Frames already in hand.
    struct Vecs(std::collections::VecDeque<orrery_agui::Frame>);

    #[async_trait]
    impl Frames for Vecs {
        async fn next_frame(&mut self) -> Option<orrery_agui::Frame> {
            self.0.pop_front()
        }
    }

    /// The package names the entry this crate links, and says what it is for.
    #[test]
    fn its_manifest_names_the_entry_it_links() {
        assert!(
            MANIFEST.contains(&format!("entry = \"{ENTRY}\"")),
            "{MANIFEST}"
        );
        assert!(MANIFEST.contains("role = \"human\""));
        assert!(MANIFEST.contains("runtime = \"native\""));
        assert!(
            factory()
                .open(RenderCtx {
                    tty: false,
                    interactive: false,
                    conn: orrery_proto::ConnId::LOCAL,
                })
                .is_ok()
        );
    }

    /// With no terminal, opening still succeeds: a piped session is meant to
    /// show the turn, not to fail.
    #[tokio::test]
    async fn without_a_terminal_it_draws_headlessly() {
        let mut renderer = Factory
            .open(RenderCtx {
                tty: false,
                interactive: false,
                conn: orrery_proto::ConnId::LOCAL,
            })
            .expect("a headless renderer always opens");
        let mut frames = Vecs(std::collections::VecDeque::new());
        renderer
            .render(&mut frames, &NoControl)
            .await
            .expect("an empty session draws nothing and succeeds");
    }
}
