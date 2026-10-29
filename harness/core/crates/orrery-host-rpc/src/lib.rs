//! Extension hosts that run a child process: node, python and plain process children, contained per platform.
//!
//! # What a child process buys, and what it does not
//!
//! It buys a real boundary for file descriptors and for the host's memory: a
//! guest cannot corrupt the harness's heap and cannot see its handles. It does
//! **not** buy an OS boundary — the child runs with this process's privileges
//! (translation #13). The SDK's loader hook is a convenience, not a guarantee;
//! wasm (plan 14) is the runtime with a real boundary.
//!
//! - [`contain`] — Job Object on Windows, process group on unix. The one module
//!   in the harness that writes `unsafe`.
//! - [`spawn`] — starting a guest and holding on to it.
//! - [`protocol`] — what the two sides say to each other.
//! - [`connection`] — the [`Connection`] a supervisor talks through, and an
//!   in-memory pair for tests.
//! - [`supervisor`] — the one way to reach an extension's process: lazy
//!   start, idle parking, crash backoff, heartbeat (decision 0066 §2).
//! - [`broker_bridge`] — the guest calling back into the broker.
//! - [`node`] — the host itself, built from one
//!   [`RuntimeDef`](orrery_ext_api::runtime::RuntimeDef).
//! - [`offers_cache`] — what an extension offers, kept by executable hash so
//!   a load need not start it (decision 0066 §8).
//! - [`first_party`] — the runtimes this build registers for itself, through
//!   the same door a stranger's goes through.
//! - [`workflow`] — a workflow engine in an extension's process: `check`
//!   and `run` down the connection, each step back up it (plan 39 P8).
//! - [`grader`] — graders in an extension's process: `grader/grade` down
//!   the connection, `session/read` and `judge/complete` back up it,
//!   answered from the host's store and judge (plan 39 P8).
//! - [`provider`] — providers in an extension's process: `provider/stream`
//!   down the connection, each `ModelEvent` a `provider/event` back up it
//!   (plan 39 P7).
//! - [`runtime`] — what an extension registers after `ext/load` (disposed
//!   when its process ends), its policy and router hooks asked over the wire
//!   with a deadline (decision 0067), and `ext/call` (plan 39 P8).
//! - [`stats`] — memory and CPU of a process, sampled on request for
//!   `extensions/status` (decision 0066 §9). Its one Windows call is the only
//!   other `unsafe`.
//!
//! Implementation plan: `harness/docs/plans/06-extension-host.md`

#![deny(missing_docs)]
#![deny(unsafe_code)]

pub mod broker_bridge;
pub mod client;
pub mod connection;
#[allow(unsafe_code, reason = "there is no safe AssignProcessToJobObject")]
pub mod contain;
pub mod first_party;
pub mod grader;
pub mod node;
pub mod offers_cache;
pub mod protocol;
pub mod provider;
pub mod runtime;
pub mod sdk;
pub mod spawn;
pub mod stats;
pub mod supervisor;
pub mod workflow;

pub use broker_bridge::BrokerBridge;
pub use connection::{Connection, in_memory_pair};
pub use contain::Containment;
pub use grader::{Gradings, RpcGrader, grader_defs};
pub use node::RpcHost;
pub use provider::{ProviderStreams, RpcProvider, provider_defs};
pub use runtime::{Door, Registrations, RpcPolicy, RpcRouter, rule_name};
pub use spawn::Guest;
pub use supervisor::{Supervisor, SupervisorConfig, SupervisorState, SupervisorStatus};
pub use workflow::{GuestCalls, RpcWorkflowEngine, WorkflowRuns};
