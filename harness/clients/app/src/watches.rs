//! The file watches the app's views hold, and what a failed view call means.
//!
//! A watch (`view.watch`) lives in the node that answered it, and ends with that node: after the node is replaced
//! (an update, decision 0180) or its link is lost, the id means nothing to the node there now. So the host keeps,
//! for each watch, the view it belongs to and the node that holds it:
//!
//! - a change (`view.changed`) goes to that view;
//! - `view.unwatch` goes to the node that holds the watch, whatever machine is focused now, and a watch whose
//!   node is gone (or that was never held) is answered here, with no call and no error;
//! - a node that went away takes its watches with it ([`Watches::forget_gone`]).
//!
//! Limits: a node numbers its watches from 1, so two machines can hand out the same id; a change with that id
//! then wakes both views (one reads for nothing). A view that is loaded again watches again by itself; nothing
//! here watches for it.
use std::collections::HashMap;

use serde_json::Value;

/// The node a watch lives in, as far as this list needs: whether it is the same one, and whether it is gone.
pub trait Holder: Clone {
    fn gone(&self) -> bool;
}

impl Holder for crate::node::Node {
    fn gone(&self) -> bool {
        crate::node::Node::gone(self)
    }
}

/// Watch id → the views that hold it (one, unless two machines gave the same id), each with its node.
pub struct Watches<N: Holder = crate::node::Node>(HashMap<String, Vec<(String, N)>>);

impl<N: Holder> Default for Watches<N> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<N: Holder> Watches<N> {
    /// `node` answered `view`'s `view.watch` with `id`.
    pub fn hold(&mut self, id: &str, view: &str, node: N) {
        let held = self.0.entry(id.to_owned()).or_default();
        held.retain(|(v, n)| v != view && !n.gone());
        held.push((view.to_owned(), node));
    }

    /// `view` stops watching `id`: the node to tell, or none when the watch is not held any more (its node went
    /// away) or never was. The watch is forgotten either way.
    pub fn release(&mut self, id: &str, view: &str) -> Option<N> {
        let held = self.0.get_mut(id)?;
        let at = held.iter().position(|(v, _)| v == view)?;
        let (_, node) = held.remove(at);
        if held.is_empty() {
            self.0.remove(id);
        }
        (!node.gone()).then_some(node)
    }

    /// The views a change of watch `id` goes to.
    pub fn views(&self, id: &str) -> Vec<String> {
        self.0.get(id).into_iter().flatten().filter(|(_, n)| !n.gone()).map(|(v, _)| v.clone()).collect()
    }

    /// Drops every watch whose node went away. Answers how many.
    pub fn forget_gone(&mut self) -> usize {
        let before = self.len();
        self.0.retain(|_, held| {
            held.retain(|(_, n)| !n.gone());
            !held.is_empty()
        });
        before - self.len()
    }

    pub fn len(&self) -> usize {
        self.0.values().map(Vec::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Why a view's call did not work, by what should happen next.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Failure {
    /// The policy said no (decision 0177): an answer, not a fault.
    Refused,
    /// This node does not have the request (decision 0180 §3): the node said so once.
    Unsupported,
    /// No node, or its link is lost: said once where it was lost; every call until then fails the same way.
    Away,
    /// The node is from before an update and waits to be replaced (decision 0180 §4): what it refuses, it may
    /// refuse only for being older (a manifest field it does not know). The person restarts the service.
    Older,
    /// Anything else: Orrery's own fault, logged as a warning and sent with the error reports.
    Fault,
}

/// What the app adds to an older node's error, so the view's own message carries the fix.
pub const OLDER_FIX: &str = "Orrery's service is from before this update and may not know this view: restart it (Commands › Restart service), then try again";

/// What kind of failure `reply` (a node's error or refusal) is, from a node that is `older` or not.
pub fn failure(reply: &Value, older: bool) -> Failure {
    if reply.get("refused").is_some() {
        Failure::Refused
    } else if reply["unsupported"] == true {
        Failure::Unsupported
    } else if reply["error"].as_str().is_some_and(|e| e.starts_with("not connected")) {
        Failure::Away
    } else if older {
        Failure::Older
    } else {
        Failure::Fault
    }
}

/// `reply` as the view gets it: an older node's error says what to do about it.
pub fn explained(mut reply: Value, kind: Failure) -> Value {
    if kind == Failure::Older
        && let Some(said) = reply["error"].as_str().map(str::to_owned)
    {
        reply["error"] = Value::String(format!("{OLDER_FIX} ({said})"));
    }
    reply
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::Cell;
    use std::rc::Rc;

    #[derive(Clone)]
    struct Fake(Rc<Cell<bool>>, u8);
    impl Holder for Fake {
        fn gone(&self) -> bool {
            self.0.get()
        }
    }
    fn node(n: u8) -> Fake {
        Fake(Rc::new(Cell::new(false)), n)
    }

    #[test]
    fn a_watch_is_released_to_the_node_that_holds_it_once() {
        let mut w = Watches::default();
        let (a, b) = (node(1), node(2));
        w.hold("w-1", "files:tree", a);
        w.hold("w-2", "changes:panel", b);
        assert_eq!(w.views("w-1"), ["files:tree"]);
        assert_eq!(w.release("w-2", "changes:panel").map(|n| n.1), Some(2), "the node that answered the watch");
        assert!(w.release("w-2", "changes:panel").is_none(), "released once");
        assert!(w.release("w-1", "changes:panel").is_none(), "another view's watch is not this view's to stop");
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn a_node_that_went_away_takes_its_watches_with_it() {
        let mut w = Watches::default();
        let (old, new) = (node(1), node(2));
        w.hold("w-6", "files:tree", old.clone());
        w.hold("w-7", "changes:panel", new);
        old.0.set(true);
        assert!(w.views("w-6").is_empty(), "no change comes from a node that is gone");
        assert!(w.release("w-6", "files:tree").is_none(), "nothing to tell: answered here, no error");
        w.hold("w-6", "files:tree", old.clone());
        assert_eq!(w.forget_gone(), 1);
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn the_new_node_gives_the_same_id_again() {
        let mut w = Watches::default();
        let (old, new) = (node(1), node(2));
        w.hold("w-1", "files:tree", old.clone());
        old.0.set(true);
        w.hold("w-1", "files:tree", new);
        assert_eq!(w.len(), 1, "the old node's entry is gone");
        assert_eq!(w.release("w-1", "files:tree").map(|n| n.1), Some(2));
    }

    #[test]
    fn two_machines_with_one_id_both_hear_the_change() {
        let mut w = Watches::default();
        w.hold("w-1", "files:tree", node(1));
        w.hold("w-1", "changes:panel", node(2));
        assert_eq!(w.views("w-1"), ["files:tree", "changes:panel"]);
    }

    #[test]
    fn a_failure_is_told_apart_by_what_to_do_next() {
        let away = json!({ "error": "not connected: the node went away; start it again with `orrery node up`" });
        let manifest = json!({ "error": "`files`'s manifest does not load: unknown field `action`" });
        assert_eq!(failure(&json!({ "refused": { "why": "no" } }), true), Failure::Refused);
        assert_eq!(failure(&json!({ "error": "x", "unsupported": true }), false), Failure::Unsupported);
        assert_eq!(failure(&away, true), Failure::Away);
        assert_eq!(failure(&json!({ "error": "not connected to the node: start it" }), false), Failure::Away);
        assert_eq!(failure(&manifest, true), Failure::Older);
        assert_eq!(failure(&manifest, false), Failure::Fault);
    }

    #[test]
    fn an_older_nodes_error_carries_the_fix_and_keeps_its_words() {
        let said = explained(json!({ "error": "unknown field `action`" }), Failure::Older);
        let text = said["error"].as_str().unwrap();
        assert!(text.starts_with(OLDER_FIX) && text.ends_with("(unknown field `action`)"), "{text}");
        let fault = json!({ "error": "boom" });
        assert_eq!(explained(fault.clone(), Failure::Fault), fault);
    }
}
