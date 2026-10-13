//! The relay (platform plan 02, harness decision 0045), both of its ends, and
//! the Orrery Cloud client the node and a person use.
//!
//! ```text
//!  client ──wss /client/<machine>/<session>──┐
//!  client ──wss /client/<machine>/<session>──┤  relay  ◄──wss /node── node (dials out)
//!                                            │    │
//!                                            └────┴── /relay/verify, /relay/presence ── Orrery Cloud
//! ```
//!
//! - [`server`]: the relay itself. Nodes dial out and keep one socket each
//!   (`/node`); clients connect to `/client/<machine>/<session>`. It forwards
//!   each client's messages to its node and back, unchanged, and carries
//!   nothing else (platform decision 0007 section 3).
//! - [`link`]: the node's end: dial out, prove the node's key, serve each
//!   client the relay opens as a [message
//!   channel](orrery_transport::listener::channel), re-dial with backoff.
//! - [`protocol`]: the envelope on the node's socket.
//! - [`cloud`]: the control plane's REST API, as the relay, a node and a
//!   person's CLI call it.

#![forbid(unsafe_code)]

pub mod cloud;
pub mod devcert;
pub mod link;
pub mod protocol;
pub mod server;

/// The message a node signs to sign in to the control plane (`/node/auth`)
/// over its challenge.
#[must_use]
pub fn node_auth_message(nonce: &str, machine_id: &str, timestamp: i64) -> String {
    format!("orrery-node-auth:v2:{nonce}:{machine_id}:{timestamp}")
}

/// The message a node signs to answer the relay's challenge.
#[must_use]
pub fn challenge_message(machine_id: &str, nonce: &str) -> String {
    format!("orrery-relay:{machine_id}:{nonce}")
}
