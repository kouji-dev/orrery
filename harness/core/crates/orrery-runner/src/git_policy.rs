//! Whether the agent may commit and push (platform decision 0008 §4).
//!
//! The policy moved to [`orrery_policy::git`] so the config floor and the
//! broker gate word the same answer; this re-exports it under the old names.

pub use orrery_policy::git::{Decision, GitAction, GitPolicy, Rule, names};
