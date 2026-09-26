//! What a role's agent declares, and binding it into a step (invariants 1, 8,
//! 13).
//!
//! Here, in the published protocol crate, rather than in the router: core's
//! one spawn path and any sub-agent extension both need it, and an extension
//! may depend only on published crates (decision 0009, plan 27 risk review A).

use crate::grant::{Grant, GrantSpec};
use crate::scope::AgentScope;

/// What an agent a role may be bound to declares.
///
/// Only the parts binding cares about: what it may do, and what it may see.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoleAgentDef {
    /// Its name, as a `[roles]` line spells it.
    pub name: String,
    /// What it asks for. A declaration narrows; it never substitutes.
    pub grant: GrantSpec,
    /// The tools it asks to see. Empty means "whatever the step sees".
    pub tools: Vec<String>,
}

impl RoleAgentDef {
    /// An agent that narrows nothing.
    #[must_use]
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Ask for these capabilities.
    #[must_use]
    pub fn asking(mut self, grant: GrantSpec) -> Self {
        self.grant = grant;
        self
    }

    /// Ask to see these tools.
    #[must_use]
    pub fn seeing(mut self, tools: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.tools = tools.into_iter().map(Into::into).collect();
        self
    }
}

/// Bind an agent into a step: **intersect, never widen** (invariant 1).
///
/// The grant is narrowed through
/// [`GrantSpec::apply_to`](crate::GrantSpec::apply_to), which is the one
/// operation grants have, and the visible tool set is intersected too — a
/// binding that could add a tool would be a binding that could widen a step by
/// the back door.
#[must_use]
pub fn bind_scope(step: &AgentScope, def: &RoleAgentDef) -> AgentScope {
    let grant: Grant = def.grant.apply_to(&step.grant);
    let tools = if def.tools.is_empty() {
        step.tools.clone()
    } else {
        def.tools
            .iter()
            .filter(|t| covers(&step.tools, t))
            .cloned()
            .collect()
    };
    AgentScope {
        agent: def.name.clone(),
        branch: step.branch,
        tools,
        grant,
    }
}


/// Whether a visible-tool list covers a tool, or a narrower pattern, that a
/// child asks for: `*`, the same entry, or `ext.*` over `ext.name` and
/// `ext.sub*`. A pattern wider than any entry is not covered.
#[must_use]
pub fn covers(visible: &[String], asked: &str) -> bool {
    visible.iter().any(|p| {
        p == "*"
            || p == asked
            || p.strip_suffix('*').is_some_and(|prefix| {
                asked.starts_with(prefix) && (asked.len() > prefix.len() || !asked.ends_with('*'))
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BranchId, Grant};

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_pattern_covers_what_it_matches_and_nothing_wider() {
        assert!(covers(&v(&["*"]), "builtin.read"));
        assert!(covers(&v(&["builtin.*"]), "builtin.read"));
        assert!(covers(&v(&["builtin.*"]), "builtin.r*"));
        assert!(!covers(&v(&["builtin.*"]), "*"));
        assert!(!covers(&v(&["builtin.read"]), "builtin.*"));
        assert!(!covers(&v(&["git.status"]), "git.push"));
    }

    #[test]
    fn binding_under_a_star_keeps_the_declared_tools() {
        let step = AgentScope {
            agent: "main".into(),
            branch: BranchId::new(),
            tools: v(&["*"]),
            grant: Grant::nothing(),
        };
        let bound = bind_scope(&step, &RoleAgentDef::named("reviewer").seeing(["builtin.read"]));
        assert_eq!(bound.tools, v(&["builtin.read"]), "not emptied by a pattern");
    }
}
