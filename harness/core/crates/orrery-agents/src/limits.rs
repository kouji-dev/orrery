//! How big the tree may grow (decision 0011 §1).
//!
//! Three places set limits, each only **narrowing** the one above it: core's
//! ceiling (the managed layer may lower it), the spawning extension's config
//! (its caps, checked by the extension with its own key), and the spawn
//! request. Core checks its own on every spawn, whoever asks (invariant 13).

use std::time::Duration;

/// The limits an agent spawns under.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct AgentLimits {
    /// Levels the tree may still grow below this agent. `0`: it cannot spawn.
    pub max_depth: u32,
    /// Children this agent may have. `0`: it cannot spawn.
    pub max_children: u32,
    /// Agents busy at once in the run. More wait for a slot.
    pub max_concurrent: u32,
    /// Agents in the run, the main agent included.
    pub max_agents: u32,
}

impl Default for AgentLimits {
    /// Core's ceiling. Generous on purpose: an extension's own caps are the
    /// everyday limit; this is the one nothing can exceed.
    fn default() -> Self {
        Self {
            max_depth: 4,
            max_children: 8,
            max_concurrent: 8,
            max_agents: 32,
        }
    }
}

impl AgentLimits {
    /// The config key each field is set by, for a message that names it.
    pub const DEPTH_KEY: &'static str = "tree.maxDepth";
    /// See [`AgentLimits::DEPTH_KEY`].
    pub const CHILDREN_KEY: &'static str = "tree.maxChildren";
    /// See [`AgentLimits::DEPTH_KEY`].
    pub const CONCURRENT_KEY: &'static str = "tree.maxConcurrent";
    /// See [`AgentLimits::DEPTH_KEY`].
    pub const AGENTS_KEY: &'static str = "tree.maxAgents";

    /// Field by field, the smaller of the two: a request can narrow, never
    /// widen.
    #[must_use]
    pub fn narrowed(self, asked: Self) -> Self {
        Self {
            max_depth: self.max_depth.min(asked.max_depth),
            max_children: self.max_children.min(asked.max_children),
            max_concurrent: self.max_concurrent.min(asked.max_concurrent),
            max_agents: self.max_agents.min(asked.max_agents),
        }
    }

    /// What a child of an agent with these limits gets: one level less.
    #[must_use]
    pub fn for_child(self) -> Self {
        Self {
            max_depth: self.max_depth.saturating_sub(1),
            ..self
        }
    }
}

/// When the guards of decision 0011 §2 fire.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Timing {
    /// Idle this long, a sub-agent is parked.
    pub park_after: Duration,
    /// Busy this long with no end, a sub-agent is reported stalled to its
    /// parent.
    pub stall_after: Duration,
    /// How long an `ask`, a `wait_for` or a lock waits when the caller did not
    /// say.
    pub wait: Duration,
    /// How often the watchdog looks (decision 0014 §2): a run where no agent
    /// works and some wait, at two looks in a row, is stopped.
    pub progress: Duration,
    /// How long an extension's agents may take to wind down when the run
    /// stops, before they are forced (decision 0014 §6, `[agents] closeGrace`).
    pub close_grace: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            park_after: Duration::from_secs(5 * 60),
            stall_after: Duration::from_secs(10 * 60),
            wait: Duration::from_secs(10 * 60),
            progress: Duration::from_secs(30),
            close_grace: Duration::from_secs(5),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_only_narrows() {
        let ceiling = AgentLimits::default();
        let asked = AgentLimits {
            max_depth: 10,
            max_children: 2,
            max_concurrent: 100,
            max_agents: 5,
        };
        let got = ceiling.narrowed(asked);
        assert_eq!(got.max_depth, ceiling.max_depth, "10 does not widen 4");
        assert_eq!(got.max_children, 2);
        assert_eq!(got.max_concurrent, ceiling.max_concurrent);
        assert_eq!(got.max_agents, 5);
    }

    #[test]
    fn a_child_is_one_level_shallower_and_bottoms_out() {
        let l = AgentLimits {
            max_depth: 1,
            ..AgentLimits::default()
        };
        assert_eq!(l.for_child().max_depth, 0);
        assert_eq!(l.for_child().for_child().max_depth, 0);
    }
}
