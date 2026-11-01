//! What a role's agent declares, and binding it into a step (invariants 1, 8,
//! 13).
//!
//! Here, in the published protocol crate, rather than in the router: core's
//! one spawn path and any sub-agent extension both need it, and an extension
//! may depend only on published crates (decision 0009, plan 27 risk review A).

use crate::grant::{Grant, GrantSpec};
use crate::scope::AgentScope;

/// What an agent a role may be bound to declares — and, for a persona
/// (decision 0013), who it is: its instructions, when to use it, what it runs
/// on.
///
/// Binding reads only `grant` and `tools`; the persona fields never widen
/// anything.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct RoleAgentDef {
    /// Its name, as a `[roles]` line or a spawn's `agent` spells it.
    pub name: String,
    /// What it asks for. A declaration narrows; it never substitutes.
    pub grant: GrantSpec,
    /// The tools it asks to see. Empty means "whatever the step sees".
    pub tools: Vec<String>,
    /// When to use it, for the model that delegates (decision 0013).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Its instructions: a persona file's body. Added to the harness's own
    /// system prompt, never replacing it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// The model it runs on, when the spawn names none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The effort it is asked for, when the spawn names none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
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

    /// Say when to use it.
    #[must_use]
    pub fn described(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Give it instructions (a persona's body).
    #[must_use]
    pub fn prompted(mut self, prompt: impl Into<String>) -> Self {
        self.prompt = Some(prompt.into());
        self
    }

    /// Run it on this model.
    #[must_use]
    pub fn on_model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// Ask it for this effort.
    #[must_use]
    pub fn with_effort(mut self, effort: impl Into<String>) -> Self {
        self.effort = Some(effort.into());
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
        let bound = bind_scope(
            &step,
            &RoleAgentDef::named("reviewer").seeing(["builtin.read"]),
        );
        assert_eq!(
            bound.tools,
            v(&["builtin.read"]),
            "not emptied by a pattern"
        );
    }

    #[test]
    fn a_persona_round_trips_and_its_fields_do_not_touch_scope() {
        let def = RoleAgentDef::named("code-reviewer")
            .seeing(["builtin.read"])
            .described("Reviews a change")
            .prompted("You are a code reviewer.")
            .on_model("small")
            .with_effort("low");
        let json = serde_json::to_value(&def).unwrap();
        assert_eq!(serde_json::from_value::<RoleAgentDef>(json).unwrap(), def);
        let bare: RoleAgentDef =
            serde_json::from_value(serde_json::json!({ "name": "x" })).unwrap();
        assert_eq!(
            bare,
            RoleAgentDef::named("x"),
            "every field but the name is optional"
        );
        let step = AgentScope {
            agent: "main".into(),
            branch: BranchId::new(),
            tools: v(&["builtin.read", "builtin.write"]),
            grant: Grant::nothing(),
        };
        let plain = RoleAgentDef::named("code-reviewer").seeing(["builtin.read"]);
        assert_eq!(bind_scope(&step, &def), bind_scope(&step, &plain));
    }
}
