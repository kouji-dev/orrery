//! The `orrery node` and Cloud commands (`login`, `machines`, `sessions`,
//! `handoff`), the session hosting `serve` and `acp` share with a node, and a
//! joined node's side of Orrery Cloud: its wire calls ([`wire`]) and session
//! replication ([`sync`]). The rest of the command tree is `orrery-cli-core`,
//! which reaches back here only through [`hooks`], set by the binary.

#![forbid(unsafe_code)]
// Some of the node's reporting to Cloud is only called from the `cloud` feature's code.
#![cfg_attr(not(feature = "cloud"), allow(dead_code))]

pub mod cmd;
pub mod ext_calls;
#[cfg(feature = "cloud")]
mod flows;
mod hooks;
pub mod processes;
#[cfg(feature = "cloud")]
pub mod sync;
pub mod terminal;
#[cfg(feature = "cloud")]
pub mod wire;

pub use hooks::hooks;
