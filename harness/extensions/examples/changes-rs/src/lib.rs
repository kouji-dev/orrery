//! Changes in Rust: the focused agent's folder, staged and unstaged, with the actions of `../changes`. The same
//! extension as the TypeScript one, written with `orrery-view`: the terminal ADE draws [`panel::Panel`] (the port of
//! `views/panel.tsx`), the desktop client [`desktop::Desk`] (the port of `views/desktop.tsx`). Both draw from a
//! [`controller::Controller`] over the logic in [`changes`], [`conflicts`] and [`pr`].

pub mod changes;
pub mod conflicts;
pub mod controller;
mod desktop;
mod panel;
pub mod pr;

use orrery_view::{Event, Node, View, text};

/// Which drawing runs, picked once in `init`: the desktop client's never changes while the view runs.
#[derive(Default)]
enum Changes {
    #[default]
    Starting,
    Desk(Box<desktop::Desk>),
    Panel(Box<panel::Panel>),
}

impl View for Changes {
    fn init(&mut self, _props: orrery_view::Value) {
        // Each reads its props from `state().props`.
        *self = if orrery_view::desktop() {
            Changes::Desk(Box::new(desktop::Desk::new()))
        } else {
            Changes::Panel(Box::new(panel::Panel::new()))
        };
    }

    fn render(&self) -> Node {
        match self {
            Changes::Starting => text("Reading git…"),
            Changes::Desk(d) => d.view(),
            Changes::Panel(p) => p.view(),
        }
    }

    fn handle(&mut self, e: Event) {
        match self {
            Changes::Starting => {}
            Changes::Desk(d) => d.on(&e.handler, &e.data),
            Changes::Panel(p) => p.on(&e.handler, &e.data),
        }
    }
}

orrery_view::export_view!(Changes);
