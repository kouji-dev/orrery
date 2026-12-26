//! The node and Cloud commands, one module each, as `orrery-cli-core`'s
//! `cmd` lays out the rest.

// Cloud mode: the `cloud` feature (harness decision 0059).
#[cfg(feature = "cloud")]
pub mod cloud;
#[cfg(feature = "cloud")]
pub mod cloud_sync;
#[cfg(feature = "cloud")]
pub use crate::wire as cloud_wire;
#[cfg(feature = "cloud")]
pub mod handoff;
#[cfg(feature = "cloud")]
pub mod kept;
pub mod node;
pub mod node_limits;
pub mod node_sessions;
// Split out of node_sessions, re-exported there (audit A17).
mod containers;
mod repo;
pub mod serve;
mod session_config;
// The instance's `upgrade` command.
#[cfg(feature = "cloud")]
mod upgrade;
