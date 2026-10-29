//! How an extension that runs agents closes and resumes (decision 0014 §6–7,
//! plan 29 steps 4–5).
//!
//! Core owns the agents' lineage; an extension owns the *shape* it runs them
//! in. So when a run ends or the extension unloads, core asks the extension
//! first, then enforces:
//!
//! | Hook | When | Core, after |
//! | --- | --- | --- |
//! | [`AgentLifecycle::on_close`] | the run is stopping, or the extension unloads | cancels its agents at once ([`Close::Cancel`], the default), or waits for them up to `[agents] closeGrace` ([`Close::Wait`]) |
//! | [`AgentLifecycle::on_force_close`] | the grace ran out, or the person pressed Esc again | cancels every agent the extension spawned, down the lineage, whatever it does |
//! | [`AgentLifecycle::on_resume`] | a session with its agents is continued | brings back the agents it names; the default names none |
//!
//! An extension that registers nothing gets the defaults: its agents are
//! cancelled when the run stops, and none is respawned on resume — the agent
//! that created them is told they were interrupted and re-delegates.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// What an extension wants when asked to close.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Close {
    /// Cancel its agents now.
    #[default]
    Cancel,
    /// Let them finish, up to the grace; then they are forced.
    Wait,
}

/// One agent of the interrupted run that an extension spawned.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterruptedAgent {
    /// Its id.
    pub id: String,
    /// The agent that created it.
    pub creator: String,
    /// Its last status word: `busy`, `waiting`, `idle`, `parked`, `stopped`.
    pub status: String,
}

/// What a resumed session hands an extension.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resumed {
    /// The session.
    pub session: String,
    /// Its agents that the last process left, as recorded.
    pub agents: Vec<InterruptedAgent>,
}

/// Registered with [`ExtCtx::lifecycle`] by an extension that runs agents.
///
/// [`ExtCtx::lifecycle`]: crate::offer::ExtCtx::lifecycle
#[async_trait]
pub trait AgentLifecycle: Send + Sync {
    /// The run is stopping (`reason`), or the extension unloads: stop
    /// starting agents and say how to close the ones it has.
    async fn on_close(&self, _reason: &str) -> Close {
        Close::Cancel
    }

    /// The grace ran out, or the person insisted. Must return at once; core
    /// cancels the extension's agents right after, whatever it does.
    fn on_force_close(&self) {}

    /// A session is continued: which of its interrupted agents to bring back.
    /// The default brings back none.
    async fn on_resume(&self, _resumed: &Resumed) -> Vec<String> {
        Vec::new()
    }
}
