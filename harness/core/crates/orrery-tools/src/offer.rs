//! How the visible set is offered: declared, or only searchable (decision 0082 §2).
//!
//! A [`ToolSelector`] splits the visible set into the tools declared in the
//! prompt and the tools reachable only through core's `tools.search`. The core
//! default, [`DeclareAll`], declares everything, as before. Whatever a selector
//! answers, [`Registry::offer`] keeps only names in the visible set, so a
//! selector can never widen what the model is told (invariant 8).

use async_trait::async_trait;
use orrery_proto::{AgentScope, ToolDescriptor, ToolRef};

use crate::core_tools;
use crate::registry::Registry;

/// What a selector answers: names from the visible set, as offered
/// (`descriptor.name`) or fully qualified (`ext.name`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// Declared to the model.
    pub declared: Vec<String>,
    /// Not declared; callable once `tools.search` found it.
    pub searchable: Vec<String>,
}

/// Decides which visible tools are declared and which are only searchable.
///
/// Chosen with `[tools] selector = "<name>"`; the harness adapts an
/// extension's `tools/select` hook to this. Asked once per turn, never
/// mid-pass, so the cached prefix changes at most once a turn.
#[async_trait]
pub trait ToolSelector: Send + Sync {
    /// Split `visible` for this scope's model.
    async fn select(&self, scope: &AgentScope, visible: &[ToolDescriptor]) -> Selection;

    /// The same, with the tool each descriptor names: what a selector that
    /// decides by group needs, since an offered name may be the short one.
    async fn select_offered(&self, scope: &AgentScope, visible: &[Offered]) -> Selection {
        let descriptors: Vec<ToolDescriptor> =
            visible.iter().map(|o| o.descriptor.clone()).collect();
        self.select(scope, &descriptors).await
    }
}

/// The core default: declare every visible tool.
#[derive(Copy, Clone, Debug, Default)]
pub struct DeclareAll;

#[async_trait]
impl ToolSelector for DeclareAll {
    async fn select(&self, _scope: &AgentScope, visible: &[ToolDescriptor]) -> Selection {
        Selection {
            declared: visible.iter().map(|d| d.name.clone()).collect(),
            searchable: Vec::new(),
        }
    }
}

/// One offered tool: the descriptor the model sees and the tool it names.
#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    /// The tool.
    pub r#ref: ToolRef,
    /// What the model is told.
    pub descriptor: ToolDescriptor,
}

/// This turn's offer: what goes in the prompt and what is behind the search.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    /// Declared in the prompt, in visible-set order. Holds `tools.search`
    /// when anything is searchable and the scope can reach it.
    pub declared: Vec<Offered>,
    /// Not declared; found through `tools.search`.
    pub searchable: Vec<Offered>,
}

impl Offer {
    /// The declared descriptors, for the prompt.
    #[must_use]
    pub fn descriptors(&self) -> Vec<ToolDescriptor> {
        self.declared.iter().map(|o| o.descriptor.clone()).collect()
    }
}

impl Registry {
    /// This turn's offer for a scope: the visible set, split by `selector`.
    ///
    /// Names the selector gives that are not in the visible set are dropped;
    /// a name in both lists is declared; a visible tool in neither is not
    /// offered this turn. Order is the visible set's, whatever order the
    /// selector answered in, so the prefix stays byte-stable.
    pub async fn offer(&self, scope: &AgentScope, selector: &dyn ToolSelector) -> Offer {
        let visible: Vec<Offered> = self
            .visible_refs(scope)
            .into_iter()
            .map(|(r#ref, descriptor)| Offered { r#ref, descriptor })
            .collect();
        let selection = selector.select_offered(scope, &visible).await;
        let named = |names: &[String], r: &ToolRef, d: &ToolDescriptor| {
            names.iter().any(|n| *n == d.name || *n == r.to_string())
        };

        let mut offer = Offer::default();
        for item in visible {
            if named(&selection.declared, &item.r#ref, &item.descriptor) {
                offer.declared.push(item);
            } else if named(&selection.searchable, &item.r#ref, &item.descriptor) {
                offer.searchable.push(item);
            }
        }

        if !offer.searchable.is_empty() {
            if let Some(search) = self.search_offered(scope) {
                offer.declared.push(search);
            }
        }
        offer
    }

    /// `tools.search`, when it is registered and this scope may call it.
    ///
    /// It is never in the visible set itself (core's offer filter keeps it
    /// out); it is declared here, and only when there is something to find.
    fn search_offered(&self, scope: &AgentScope) -> Option<Offered> {
        let r#ref = core_tools::search_ref();
        let entry = self.entry(&r#ref)?;
        let subject = orrery_proto::Subject::SubAgent(scope.agent.clone());
        if !self.is_callable(&r#ref, scope) || self.policy.categorically_denies(&subject, &r#ref) {
            return None;
        }
        Some(Offered {
            descriptor: ToolDescriptor {
                name: r#ref.to_string(),
                description: entry.spec.description.clone(),
                input_schema: entry.spec.input_schema.clone(),
                atomic: entry.spec.atomic,
            },
            r#ref,
        })
    }
}
