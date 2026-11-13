//! The `orrery` command tree, but its node and Cloud commands (`orrery-node`,
//! which depends on this crate). The binary is `orrery-cli`'s `main.rs`.
//!
//! # stdout is data, stderr is narration
//!
//! Logging is installed on **stderr**, always, whatever `-v` says. That is what
//! makes `orrery run --json -vv | jq` a working line rather than a trap, and
//! there is a test for it.
//!
//! # Nothing here is a back door
//!
//! The interactive path builds a kernel, puts a [`Hub`](orrery_transport::Hub)
//! in front of it and subscribes a renderer to that hub. `orrery attach` does
//! the same thing over a pipe. Neither can reach the kernel except through
//! frames and the control RPC.

#![deny(missing_docs)]
#![forbid(unsafe_code)]
// The node's reporting to Cloud is only called from the `cloud` feature's code.
#![cfg_attr(not(feature = "cloud"), allow(dead_code))]

mod agent_view;
pub mod args;
mod ask;
pub mod cmd;
pub mod control;
pub mod exit;
mod ext_view;
pub mod flows;
pub mod logging;
mod render;
pub mod session;
pub mod style;
pub mod ui;
mod view;
