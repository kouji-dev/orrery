//! The default Orrery TUI: a ratatui renderer linked into the `orrery` binary.
//!
//! # The hybrid screen
//!
//! Settled turns are printed **once** into the terminal's own scrollback, where
//! selection and the scrollwheel are the terminal's job and nothing here ever
//! repaints them. Only the turn in flight, the consent bar, the composer and the
//! footer are redrawn, at a frame budget. Codex went full-screen, then swapped
//! its history widget for an append-only log to get selection back and lost
//! streaming doing it; [`scrollback`] and [`live`] are how this client takes
//! both (§6.4).
//!
//! # This client is not privileged
//!
//! It attaches over the in-process transport exactly the way an external client
//! attaches over a pipe, and it reads [`orrery_client::SurfaceStore`], never
//! kernel state. All decoding, `seq` tracking and store mutation live in
//! `orrery-client`: **this crate draws**. Nothing here parses an AG-UI event,
//! and anything that needs to belongs in the SDK.
//!
//! # Every core surface renders
//!
//! [`widgets`] has one widget per [`orrery_proto::SurfaceKind`] and a test that
//! fails when a variant appears without one. A `custom` surface draws the
//! component registered for its kind, else its fallback (decision 0086).
//!
//! # A library, for your own client
//!
//! [`Client::builder`] is the whole client with your own [`Component`]s added,
//! keyed by element id (decision 0093); the `orrery-ratatui` executable is that
//! builder with none. The public surface is [`Client`], [`client::Builder`],
//! [`Component`] and [`components::draw`]; it follows semver from 0.1.0. The
//! rest of the crate is public for the `orrery` binary and its tests, not a
//! stable API.
//!
//! Implementation plan: `harness/docs/plans/09b-client-ratatui.md`

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod app;
pub mod client;
pub mod components;
pub mod composer;
pub mod event;
pub mod footer;
pub mod host;
pub mod live;
pub mod marks;
pub mod paint;
pub mod scrollback;
pub mod terminal;
pub mod testing;
pub mod theme;
pub mod widgets;

pub use app::{App, RestoreGuard};
pub use client::Client;
pub use components::Component;
pub use composer::Composer;
pub use event::{FrameSource, Outgoing, VecSource};
pub use footer::Footer;
pub use live::LiveRegion;
pub use scrollback::{HeadlessScrollback, Recording, Scrollback};
pub use theme::Theme;
