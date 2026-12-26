//! The session runner (platform plan 07, decisions 0006 and 0008).
//!
//! - [`detect`]: a repository → [`EnvironmentManifest`], deterministically.
//! - [`manifest`]: `.orrery/environment.toml`, its merge over detection, and
//!   the proposed file for a first run.
//! - [`runner`]: one Docker container per session from the universal image,
//!   limits, sidecars, setup, the per-repo cache layer, hibernate/resume.
//! - [`egress`]: the gate a session on a filtered network reaches the
//!   internet through.
//! - [`watch`]: live file changes in the workspace, as the AG-UI `CUSTOM`
//!   event `orrery.session.changes`.
//! - [`git_policy`]: whether the agent may commit and push.
//! - [`limits`]: a session's limits from `[node]` and `[session]` (decision 0009).
//! - [`session_runner`]: the [`SessionRunner`] trait both runners implement.
//! - `k8s` (feature `k8s`): one pod per session on a cluster, a warm pool
//!   (platform decision 0015, plan 13).
//!
//! The wiring into `orrery node` is described in the README.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod cache;
pub mod detect;
pub mod egress;
pub mod git_policy;
pub mod limits;
pub mod manifest;
pub mod runner;
pub mod session_runner;
pub mod watch;

#[cfg(feature = "k8s")]
pub mod k8s;

pub use detect::detect;
pub use git_policy::{Decision, GitAction, GitPolicy, Rule};
pub use manifest::{
    EnvironmentFile, EnvironmentManifest, Install, Resolved, Resources, Service, Source, Toolchain,
};
pub use runner::{
    Container, ExtraMount, Limits, OutputLine, Runner, RunnerConfig, RunnerError, SetupReport,
    State,
};
pub use session_runner::SessionRunner;
pub use watch::{Batch, ChangeKind, ChangeSet, FileChanged, Watch};
