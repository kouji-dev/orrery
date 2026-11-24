//! The Orrery app (`orrery --ade`, decisions 0140–0148) as a library: the
//! binary `orrery-app` is `main.rs`; the headless tests drive the same parts.

pub mod bundles;
pub mod compile;
pub mod extensions;
pub mod host;
pub mod layout;
pub mod machines;
pub mod node;
pub mod saved;
pub mod session;
pub mod surfaces;
pub mod tui;
pub mod views;
pub mod wasm_views;
pub mod window;
