//! Terminal setup and teardown, and the real [`Scrollback`].
//!
//! # Two ways to hold the terminal
//!
//! - **Fullscreen** ([`setup_fullscreen`]), for a person at the keyboard. The
//!   host declares `layout: fullscreen` (decision 0002,
//!   `harness/docs/decisions/0002-declarative-ui-tree.md`): this client takes
//!   the alternate screen, draws the whole document every frame, and scrolls
//!   the thread itself, virtualized. The wheel is captured so it can scroll
//!   the thread; text is selected with **Shift+drag**, the terminal's own
//!   bypass of mouse capture. That is the price §6.4 of the architecture
//!   named — selection moves to Shift, scrollback becomes ours — and 0002
//!   accepted it knowingly.
//! - **Inline** ([`setup`]), for watching a session (`attach`, `replay`) and for
//!   a session that declares no layout: the primary screen, settled turns
//!   written into the terminal's own scrollback, no mouse capture.
//!
//! # Raw mode is undone on the way out, panic or not
//!
//! A panic in a widget must not leave somebody's shell in raw mode with no
//! echo, and "restore at the end of the loop" does not survive an unwind. Two
//! things together do: a [`RestoreGuard`] whose `Drop` restores, and a panic
//! hook that restores **before** the default hook prints, so the backtrace
//! lands in a terminal that can render it.
//!
//! This bookkeeping lives here rather than in the binary because this crate is
//! what puts the terminal into raw mode in the first place; a client that owns
//! `setup` and leaves `restore` to its embedder owns half a resource.

use std::io::{Stdout, Write, stdout};
use std::sync::atomic::{AtomicBool, Ordering};

use crossterm::ExecutableCommand;
use crossterm::cursor::{SetCursorStyle, Show};
// Only the console API path forwards to crossterm's own mouse capture.
#[cfg(windows)]
use crossterm::event::EnableMouseCapture;
use crossterm::event::{
    DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
    EnableFocusChange,
};
use crossterm::terminal::{Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use ratatui::backend::CrosstermBackend;
use ratatui::buffer::Buffer;
use ratatui::{Terminal, TerminalOptions, Viewport};

use crate::app::RestoreGuard;
use crate::scrollback::Scrollback;

/// Whether this process has put a terminal into raw mode that is still raw.
///
/// Read by the panic hook, which runs on whichever thread panicked and cannot
/// be handed a guard.
static RAW: AtomicBool = AtomicBool::new(false);

/// Whether this process is on the alternate screen with the mouse captured,
/// and has to give both back.
static FULLSCREEN: AtomicBool = AtomicBool::new(false);

/// Whether this process set the terminal's default colours to a palette's
/// (paper), and has to give the terminal's own back.
static COLOURED: AtomicBool = AtomicBool::new(false);

/// The escapes that make a palette the terminal's default background and
/// foreground (OSC 11 / OSC 10), or give the terminal's own back (OSC 111 /
/// OSC 110). Only paper sets them: graphite draws on the terminal's own
/// background, as it always has, and mono and ansi-16 are the terminal's.
#[must_use]
pub fn default_colours(kind: crate::paint::ThemeKind) -> &'static str {
    match kind {
        crate::paint::ThemeKind::Paper => "\x1b]11;#f2f2f2\x07\x1b]10;#3b3b3b\x07",
        _ => "\x1b]111\x07\x1b]110\x07",
    }
}

/// Make the terminal's default colours follow the palette (decision 0017):
/// paper sets them, anything else gives the terminal's own back. A change
/// only: nothing is written when nothing moves.
pub fn follow_palette(kind: crate::paint::ThemeKind) {
    let paper = kind == crate::paint::ThemeKind::Paper;
    if COLOURED.swap(paper, Ordering::SeqCst) == paper {
        return;
    }
    let mut out = stdout();
    let _ = out.write_all(default_colours(kind).as_bytes());
    let _ = out.flush();
}

/// Install a panic hook that restores the terminal first.
///
/// Idempotent, and cheap when nothing ever enters raw mode: the hook checks
/// [`RAW`] and does nothing when no terminal was touched. A binary that may
/// never draw can still call this at startup.
pub fn install_panic_hook() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore();
            previous(info);
        }));
    });
}

/// Put the terminal into the mode this client draws in, and remember that we
/// did.
///
/// Raw mode and bracketed paste, on the primary screen, with an inline
/// viewport: the watching mode. [`setup_fullscreen`] is the interactive one.
///
/// # Errors
///
/// Whatever the terminal said. A process with no tty fails here, which is the
/// cue to fall back to a headless renderer rather than to give up.
pub fn setup() -> std::io::Result<Terminal<CrosstermBackend<Stdout>>> {
    install_panic_hook();
    enable_raw_mode()?;
    let mut out = stdout();
    out.execute(EnableBracketedPaste)?;
    // The caret is a steady block where typing goes (decisions 0004, 0018).
    out.execute(SetCursorStyle::SteadyBlock)?;
    // **Inline**, not fullscreen. `insert_before` — how a settled turn reaches
    // scrollback — does nothing at all on any other viewport, so a fullscreen
    // terminal dropped every finished turn off the screen the moment it
    // settled: the answer streamed, then vanished. Two thirds of the screen is
    // live; the rest is the transcript, scrolling up into the terminal's own
    // history as turns settle.
    let rows = crossterm::terminal::size().map_or(24, |(_, rows)| rows);
    let terminal = Terminal::with_options(
        CrosstermBackend::new(out),
        TerminalOptions {
            viewport: Viewport::Inline(live_rows(rows)),
        },
    )?;
    RAW.store(true, Ordering::SeqCst);
    Ok(terminal)
}

/// Mouse reporting for the buttons and the wheel, and nothing else.
///
/// `EnableMouseCapture` also asks for any-motion tracking (mode 1003): every
/// move of the mouse over the window is an event, each one woke the loop,
/// and scrolling lagged behind them. A click (to open a fold) and the wheel
/// are all this client reads.
struct CaptureButtons;

impl crossterm::Command for CaptureButtons {
    fn write_ansi(&self, f: &mut impl std::fmt::Write) -> std::fmt::Result {
        // 1002: press, release, the wheel, and motion only while a button
        // is held — a drag on the scrollbar, never a hover. 1006: SGR
        // coordinates, so a wide terminal's columns past 223 still report.
        f.write_str("\x1b[?1002h\x1b[?1006h")
    }

    #[cfg(windows)]
    fn execute_winapi(&self) -> std::io::Result<()> {
        // The console API has no motion-free mode; its events are dropped in
        // the reader, off the drawing loop.
        EnableMouseCapture.execute_winapi()
    }

    #[cfg(windows)]
    fn is_ansi_code_supported(&self) -> bool {
        EnableMouseCapture.is_ansi_code_supported()
    }
}

/// Take the whole terminal: raw mode, the alternate screen, the wheel and
/// bracketed paste. What an interactive session draws its declared layout in.
///
/// # Errors
///
/// Whatever the terminal said; the caller falls back to [`setup`] or to a
/// headless renderer.
pub fn setup_fullscreen() -> std::io::Result<Terminal<CrosstermBackend<Stdout>>> {
    install_panic_hook();
    enable_raw_mode()?;
    RAW.store(true, Ordering::SeqCst);
    let mut out = stdout();
    out.execute(EnterAlternateScreen)?;
    // Not every terminal hands over a blank alternate screen (some emulators
    // keep what the main screen showed): what was printed before - a trust
    // answer's confirmation, say - would sit under the first frame, and the
    // diffing renderer never repaints cells it believes are already blank.
    out.execute(Clear(ClearType::All))?;
    FULLSCREEN.store(true, Ordering::SeqCst);
    out.execute(CaptureButtons)?;
    out.execute(EnableBracketedPaste)?;
    // Whether the window has focus: a turn that ends while it is away rings
    // (element L2·36).
    out.execute(EnableFocusChange)?;
    // The caret is the design's block where typing goes, steady: a blinking
    // one flashes the input every second (decisions 0004, 0007, 0018).
    out.execute(SetCursorStyle::SteadyBlock)?;
    Terminal::with_options(
        CrosstermBackend::new(out),
        TerminalOptions {
            viewport: Viewport::Fullscreen,
        },
    )
}

/// Ask the terminal what it can show, once, before the first key is read
/// (decision 0043): raw mode is on and nothing reads stdin yet. Kitty,
/// iTerm2 or Sixel images, its cell size, at most 200 ms; a silent terminal
/// (or a pipe) gets the pixel mark. `ORRERY_GRAPHICS=kitty|iterm2|sixel|none`
/// decides without asking. Truecolor follows [`crate::host::detect_theme`].
pub fn probe_graphics() {
    use orrery_anim::{Caps, detect::DEFAULT_CELL};
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let grid = crossterm::terminal::size().unwrap_or((80, 24));
    let mut out = stdout();
    // `input` ends with this block: that gives the console its input mode back
    // and discards the reply bytes nobody read (a no-op where it has no Drop).
    let caps = {
        let mut input = orrery_anim::StdinReplies::new();
        orrery_anim::probe(&mut out, &mut input, &env, grid).unwrap_or(Caps {
            protocol: None,
            cell_px: DEFAULT_CELL,
        })
    };
    let truecolor = crate::host::detect_theme() != crate::paint::ThemeKind::Ansi16;
    crate::marks::configure(caps, truecolor, false);
}

/// Draw one frame without a flashing cursor (decision 0033 §3).
///
/// ratatui on its own writes a frame's cells with the cursor still shown from
/// the frame before, then shows it at the last cell it wrote, then moves it to
/// the caret — and `Stdout` hands the terminal a large frame in 1 KiB pieces,
/// so the cursor was seen jumping across the banner's mark, a running agent's
/// mark and the input while anything animated. Here the frame is one
/// synchronized update (mode 2026, ignored where unsupported), the cursor is
/// hidden before the first cell, and shown only once it stands at the caret
/// `draw` returns. No caret: it stays hidden. The caret stays the steady block
/// set up once (decision 0018).
///
/// # Errors
///
/// Whatever the terminal said.
pub fn draw_frame<W: Write>(
    terminal: &mut Terminal<CrosstermBackend<W>>,
    draw: impl FnOnce(&mut Buffer) -> Option<ratatui::layout::Position>,
) -> std::io::Result<()> {
    use crossterm::QueueableCommand;
    use crossterm::cursor::Hide;
    use crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate};
    terminal
        .backend_mut()
        .queue(BeginSynchronizedUpdate)?
        .queue(Hide)?;
    let mut caret = None;
    // No cursor position on the frame: ratatui then hides it after the cells,
    // which it already is.
    terminal.draw(|f| caret = draw(f.buffer_mut()))?;
    // The mark's image goes on top of the cells, still inside the update and
    // before the cursor is shown, so nothing is seen half-drawn and no escape
    // is written while the caret is visible.
    let size = terminal.size()?;
    crate::marks::emit(terminal.backend_mut(), (size.width, size.height))?;
    if let Some(at) = caret {
        terminal.set_cursor_position(at)?;
        terminal.show_cursor()?;
    }
    terminal.backend_mut().queue(EndSynchronizedUpdate)?;
    terminal.backend_mut().flush()
}

/// How many rows the live region gets on a terminal this tall.
#[must_use]
pub fn live_rows(rows: u16) -> u16 {
    (rows.saturating_mul(2) / 3).max(10).min(rows)
}

/// Undo [`setup`]. Safe to call twice, and called from a `Drop` and from the
/// panic hook.
///
/// Errors are swallowed on purpose: this runs while unwinding from a panic, and
/// a second failure there would replace the useful message with a useless one.
pub fn restore() {
    if COLOURED.swap(false, Ordering::SeqCst) {
        let mut out = stdout();
        let _ = out.write_all(default_colours(crate::paint::ThemeKind::Graphite).as_bytes());
    }
    if FULLSCREEN.swap(false, Ordering::SeqCst) {
        let mut out = stdout();
        // Kitty keeps an image until it is told to drop it.
        if let Some(delete) = crate::marks::cleanup() {
            let _ = out.write_all(delete.as_bytes());
        }
        let _ = out.execute(DisableMouseCapture);
        let _ = out.execute(DisableFocusChange);
        let _ = out.execute(LeaveAlternateScreen);
    }
    if RAW.swap(false, Ordering::SeqCst) {
        let mut out = stdout();
        // Its last status record goes with it (decision 0205).
        let _ = out.write_all(b"\x1b]7501;state=clear\x07");
        // The cursor goes back as the person had it: their shape, shown.
        let _ = out.execute(SetCursorStyle::DefaultUserShape);
        let _ = out.execute(Show);
        let _ = out.execute(DisableBracketedPaste);
        let _ = disable_raw_mode();
        let _ = out.flush();
    }
}

/// Whether this process still holds a terminal in raw mode.
///
/// Only the tests read it today; it is the observable half of the contract this
/// bookkeeping exists for, so it is public rather than hidden behind a cfg.
#[must_use]
pub fn is_raw() -> bool {
    RAW.load(Ordering::SeqCst)
}

/// A guard that restores on the way out, panic or not.
#[must_use]
pub fn guard() -> RestoreGuard<fn()> {
    RestoreGuard::new(restore as fn())
}

/// The real scrollback: `ratatui`'s `insert_before`.
pub struct TerminalScrollback<'a, W: Write> {
    terminal: &'a mut Terminal<CrosstermBackend<W>>,
    width: u16,
}

impl<'a, W: Write> TerminalScrollback<'a, W> {
    /// Wrap a terminal.
    pub fn new(terminal: &'a mut Terminal<CrosstermBackend<W>>, width: u16) -> Self {
        Self { terminal, width }
    }
}

impl<W: Write> Scrollback for TerminalScrollback<'_, W> {
    fn width(&self) -> u16 {
        self.width
    }

    fn insert_before(
        &mut self,
        height: u16,
        render: &mut dyn FnMut(&mut Buffer),
    ) -> std::io::Result<()> {
        self.terminal
            .insert_before(height.max(1), |buf| render(buf))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both tests read and write the one process-wide raw flag, and the test
    /// runner runs them on two threads at once: one set it while the other
    /// asserted it clear. They take turns.
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A panic inside the TUI path leaves the terminal restored.
    ///
    /// The raw-mode *flag* is what is asserted rather than a real tty: a test
    /// process has no terminal to put into raw mode, and the thing that could
    /// break is the bookkeeping — a guard that does not fire, or a panic hook
    /// that never installed. Both are exercised here for real.
    #[test]
    fn panic_restores_the_terminal() {
        let _turn = SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        install_panic_hook();
        RAW.store(true, Ordering::SeqCst);

        let panicked = std::panic::catch_unwind(|| {
            let _guard = guard();
            panic!("a widget went wrong");
        });

        assert!(panicked.is_err(), "the panic was not swallowed");
        assert!(!is_raw(), "raw mode is off after a panic in the TUI path");
    }

    /// Interrupted before anything was set up, there is nothing to undo — and
    /// undoing it twice is still safe.
    #[test]
    fn restoring_twice_is_fine() {
        let _turn = SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        restore();
        restore();
        assert!(!is_raw());
    }

    /// Decision 0017: paper sets the terminal's default background and
    /// foreground; every other palette gives the terminal's own back.
    #[test]
    fn paper_is_the_terminal_s_default_colours_and_the_rest_restore_them() {
        use crate::paint::ThemeKind;
        assert_eq!(
            default_colours(ThemeKind::Paper),
            "\x1b]11;#f2f2f2\x07\x1b]10;#3b3b3b\x07"
        );
        for kind in [ThemeKind::Graphite, ThemeKind::Ansi16, ThemeKind::Mono] {
            assert_eq!(default_colours(kind), "\x1b]111\x07\x1b]110\x07");
        }
    }
}
