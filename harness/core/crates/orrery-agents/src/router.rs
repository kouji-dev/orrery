//! Where a message goes: the user's delegation algorithm (decision 0008 §3).
//!
//! A router is an extension contribution. It sees the envelope and a view of
//! the run, and answers with a [`Route`]. It decides *where*; core still
//! applies availability, locks and the policy afterwards, so a router can
//! refuse or redirect a message but never force one onto a closed agent.

use orrery_proto::{AgentInfo, MessageMode};

/// One message, before it is delivered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Envelope {
    /// Who sent it: an agent id, `person`, or `ext:<id>`.
    pub from: String,
    /// Whom it is for.
    pub to: String,
    /// How it asks to be delivered.
    pub mode: MessageMode,
    /// What it says.
    pub text: String,
}

/// A router's answer.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// Deliver it as asked.
    Deliver,
    /// Deliver it, but as a queued message whatever it asked.
    Queue,
    /// Send it to another agent instead.
    Redirect(String),
    /// Refuse it.
    Reject {
        /// Why, in words the sender's model can act on.
        reason: String,
    },
}

/// The agents of the run, as a router sees them.
#[derive(Clone, Debug, Default)]
pub struct RunView {
    /// Every agent, main first.
    pub agents: Vec<AgentInfo>,
}

impl RunView {
    /// One agent by id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&AgentInfo> {
        self.agents.iter().find(|a| a.id == id)
    }

    /// Whether `a` and `b` share a parent (and are not the same agent).
    #[must_use]
    pub fn siblings(&self, a: &str, b: &str) -> bool {
        a != b
            && match (self.get(a), self.get(b)) {
                (Some(x), Some(y)) => x.parent.is_some() && x.parent == y.parent,
                _ => false,
            }
    }
}

/// The delegation algorithm.
pub trait Router: Send + Sync {
    /// Where this message goes.
    fn route(&self, envelope: &Envelope, run: &RunView) -> Route;
}

/// Deliver everything as asked; availability and locks do the rest.
#[derive(Copy, Clone, Debug, Default)]
pub struct DefaultRouter;

impl Router for DefaultRouter {
    fn route(&self, _envelope: &Envelope, _run: &RunView) -> Route {
        Route::Deliver
    }
}

/// "Siblings never talk directly; everything goes to the parent": the example
/// router of decision 0008, and a fixture for tests.
#[derive(Copy, Clone, Debug, Default)]
pub struct SiblingsViaParent;

impl Router for SiblingsViaParent {
    fn route(&self, envelope: &Envelope, run: &RunView) -> Route {
        if run.siblings(&envelope.from, &envelope.to)
            && let Some(parent) = run.get(&envelope.from).and_then(|a| a.parent.clone())
        {
            return Route::Redirect(parent);
        }
        Route::Deliver
    }
}
