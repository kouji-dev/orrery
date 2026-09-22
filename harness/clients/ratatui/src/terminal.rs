//! Terminal setup and teardown, and the real [`Scrollback`].
//!
//! # No alternate screen
//!
//! Deliberate, and the single most load-bearing line in this module. The
//! alternate screen is a second buffer with no scrollback: entering it is how a
//! full-screen TUI throws away the transcript the moment it exits. This client
//! stays on the primary screen so that everything it printed is still there
//! afterwards, in the terminal's own history, selectable and greppable.
//!
//! # No mouse capture, ever
//!
//! Open question 3, decided here. `crossterm` can enable mouse reporting, and
//! doing so makes the terminal hand click-and-drag to this process instead of
//! using it to select text. Native selection is the entire reason the hybrid
//! model exists — it is why settled turns go to scrollback rather than into a
//! widget. Capturing the mouse would buy a clickable option list and cost the
//! feature the architecture was designed around, and the workaround terminals
//! offer (hold shift to select) is an undiscoverable tax on every copy.
//!
//! This will be proposed again, because clickable lists demo well. The answer
//! is no: keyboard selection covers the same ground, and [`EnableMouseCapture`]
//! is not imported by this crate on purpose.
//!
//! [`EnableMouseCapture`]: https://docs.rs/crossterm/latest/crossterm/event/struct.EnableMouseCapture.html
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
use crossterm::event::{DisableBracketedPaste, EnableBracketedPaste};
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
/// Raw mode and bracketed paste. Not the alternate screen, and not mouse
/// capture; see the module docs for why neither is an oversight.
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
    if RAW.swap(false, Ordering::SeqCst) {
        let mut out = stdout();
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
}
