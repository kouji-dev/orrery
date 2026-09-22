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
use orrery_client_host::{
    ClientDef, Control, Frames, RenderCtx, RenderError, Renderer, RendererFactory, Role,
};

use crate::app::App;
use crate::event::Outgoing;
use crate::scrollback::HeadlessScrollback;
use crate::terminal;

/// The id this renderer registers under.
pub const ID: &str = "ratatui";

/// How wide to draw when there is no terminal to ask.
const HEADLESS_WIDTH: u16 = 80;

/// What to register.
#[must_use]
pub fn def() -> ClientDef {
    ClientDef::in_process(ID, "the built-in TUI", Role::Human, Arc::new(Factory))
}

/// Opens the TUI, or its headless twin when there is no terminal.
#[derive(Clone, Copy, Debug, Default)]
pub struct Factory;

impl RendererFactory for Factory {
    fn open(&self, ctx: RenderCtx) -> Result<Box<dyn Renderer>, RenderError> {
        if ctx.tty {
            // `setup` installs the panic hook, so a widget that panics cannot
            // leave somebody's shell in raw mode. A terminal that refuses is
            // not an error: it is the cue to draw into a buffer instead, which
            // is what a piped session has always done.
            if let Ok(terminal) = terminal::setup() {
                let width = terminal.size().map_or(HEADLESS_WIDTH, |s| s.width);
                return Ok(Box::new(Tui {
                    terminal,
                    app: App::new(width),
                    width,
                    interactive: ctx.interactive,
                    _guard: terminal::guard(),
                }));
            }
        }
        Ok(Box::new(Headless {
            app: App::new(HEADLESS_WIDTH),
            sink: HeadlessScrollback::new(HEADLESS_WIDTH),
        }))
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
        terminal::restore();
        outcome
    }
}

impl Tui {
    /// A person at the keyboard: frames in, intents out.
    async fn converse(
        &mut self,
        frames: &mut dyn Frames,
        control: &dyn Control,
    ) -> Result<(), RenderError> {
        let mut keys = key_reader();
        loop {
            tokio::select! {
                batch = frames.next_batch() => {
                    if batch.is_empty() {
                        break;
                    }
                    for frame in &batch {
                        for out in self.app.apply(frame) {
                            send(control, out);
                        }
                    }
                }
                input = keys.recv() => {
                    let Some(input) = input else { break };
                    let outs = match input {
                        Input::Key(key) => self.app.key(key),
                        // Bracketed paste arrives whole. Dropping it is how a
                        // pasted API key never reached the form asking for it.
                        Input::Paste(text) => {
                            self.app.paste(&text);
                            Vec::new()
                        }
                    };
                    for out in outs {
                        if matches!(out, Outgoing::Exit) {
                            self.flush()?;
                            return Ok(());
                        }
                        send(control, out);
                    }
                }
            }
            self.flush()?;
            let app = &mut self.app;
            self.terminal.draw(|f| app.draw(f.buffer_mut()))?;
        }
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
}

/// Keys and pastes, off the blocking reader `crossterm` gives and onto the loop.
fn key_reader() -> tokio::sync::mpsc::UnboundedReceiver<Input> {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        while let Ok(event) = crossterm::event::read() {
            let input = match event {
                // Windows reports a press and a release for every key; only the
                // press is a keystroke.
                crossterm::event::Event::Key(key)
                    if key.kind != crossterm::event::KeyEventKind::Release =>
                {
                    Input::Key(key)
                }
                crossterm::event::Event::Paste(text) => Input::Paste(text),
                _ => continue,
            };
            if tx.send(input).is_err() {
                return;
            }
        }
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_client_host::{ClientKind, NoControl};

    /// Frames already in hand.
    struct Vecs(std::collections::VecDeque<orrery_agui::Frame>);

    #[async_trait]
    impl Frames for Vecs {
        async fn next_frame(&mut self) -> Option<orrery_agui::Frame> {
            self.0.pop_front()
        }
    }

    /// The registration says what it is for, not what it is called internally.
    #[test]
    fn it_registers_as_a_human_renderer() {
        let def = def();
        assert_eq!(def.id, ID);
        assert_eq!(def.role, Role::Human);
        assert!(matches!(def.kind, ClientKind::InProcess(_)));
    }

    /// With no terminal, opening still succeeds: a piped session is meant to
    /// show the turn, not to fail.
    #[tokio::test]
    async fn without_a_terminal_it_draws_headlessly() {
        let mut renderer = Factory
            .open(RenderCtx {
                tty: false,
                interactive: false,
            })
            .expect("a headless renderer always opens");
        let mut frames = Vecs(std::collections::VecDeque::new());
        renderer
            .render(&mut frames, &NoControl)
            .await
            .expect("an empty session draws nothing and succeeds");
    }
}
