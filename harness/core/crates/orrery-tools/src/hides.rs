//! Per-session hides: `tools.hide` and `tools.show` (decision 0082 §1).
//!
//! An extension narrows what this session's model is told. It is an
//! [`OfferFilter`], so it can only take tools away: the visible set is still
//! exists ∩ scope ∩ policy ∩ live, and a hide narrows that further. `show`
//! lifts only the calling extension's own hides; nothing it says shows a tool
//! the visible set excludes, or one another extension hid.
//!
//! One [`Hides`] per session, added with
//! [`Registry::with_offer`](crate::Registry::with_offer). A change takes effect
//! the next time the visible set is computed, which the kernel does at turn
//! boundaries only (§4).

use globset::{Glob, GlobMatcher};
use indexmap::IndexMap;
use orrery_proto::{AgentScope, ExtId, ToolRef};
use parking_lot::RwLock;

use crate::registry::OfferFilter;

/// One rule: a glob and whether it hides or shows.
#[derive(Clone, Debug)]
struct Rule {
    pattern: String,
    matcher: GlobMatcher,
    hide: bool,
}

/// The hides of one session, keyed by the extension that made them.
#[derive(Debug, Default)]
pub struct Hides {
    by_ext: RwLock<IndexMap<ExtId, Vec<Rule>>>,
}

impl Hides {
    /// An empty set: hides nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Hide every tool matching one of `globs` (against `ext.name` or the
    /// short name), on behalf of `ext`.
    ///
    /// # Errors
    ///
    /// A glob that does not parse, naming it. Nothing is hidden then.
    pub fn hide(&self, ext: &ExtId, globs: &[String]) -> Result<(), globset::Error> {
        self.push(ext, globs, true)
    }

    /// Lift `ext`'s own hides for every tool matching one of `globs`.
    ///
    /// Another extension's hide stays: a tool is hidden while any extension
    /// still hides it. An extension that hid nothing has nothing to lift.
    ///
    /// # Errors
    ///
    /// A glob that does not parse, naming it. Nothing changes then.
    pub fn show(&self, ext: &ExtId, globs: &[String]) -> Result<(), globset::Error> {
        if !self.by_ext.read().contains_key(ext) {
            return Ok(());
        }
        self.push(ext, globs, false)
    }

    /// Drop every hide `ext` made.
    pub fn clear(&self, ext: &ExtId) {
        self.by_ext.write().shift_remove(ext);
    }

    /// Whether some extension hides this tool now.
    #[must_use]
    pub fn hidden(&self, r#ref: &ToolRef) -> bool {
        let full = r#ref.to_string();
        self.by_ext.read().values().any(|rules| {
            // The last rule that matches wins, so `hide mcp.*` then
            // `show mcp.github.*` leaves the GitHub tools offered.
            rules
                .iter()
                .rev()
                .find(|r| r.matcher.is_match(&full) || r.matcher.is_match(&r#ref.name))
                .is_some_and(|r| r.hide)
        })
    }

    fn push(&self, ext: &ExtId, globs: &[String], hide: bool) -> Result<(), globset::Error> {
        let rules = globs
            .iter()
            .map(|p| {
                Ok(Rule {
                    pattern: p.clone(),
                    matcher: Glob::new(p)?.compile_matcher(),
                    hide,
                })
            })
            .collect::<Result<Vec<_>, globset::Error>>()?;
        let mut by_ext = self.by_ext.write();
        let list = by_ext.entry(ext.clone()).or_default();
        for rule in rules {
            // The same pattern again replaces its earlier rule, so a hide/show
            // toggle does not grow the list without bound.
            list.retain(|r| r.pattern != rule.pattern);
            list.push(rule);
        }
        if list.iter().all(|r| !r.hide) {
            by_ext.shift_remove(ext);
        }
        Ok(())
    }
}

impl OfferFilter for Hides {
    fn offered(&self, _scope: &AgentScope, r#ref: &ToolRef) -> bool {
        !self.hidden(r#ref)
    }
}
