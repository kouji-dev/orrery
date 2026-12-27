//! The file watches the app's views hold, and what a failed view call means.
//!
//! A watch (`view.watch`) lives in the node that answered it, and ends with that node: after the node is replaced
//! (an update, decision 0180) or its link is lost, the id means nothing to the node there now. So the host keeps,
//! for each watch, the view it belongs to and the node that holds it:
//!
//! - a change (`view.changed`) goes to that view;
//! - `view.unwatch` goes to the node that holds the watch, whatever machine is focused now, and a watch whose
//!   node is gone (or that was never held) is answered here, with no call and no error;
//! - a node that went away takes its watches with it ([`Watches::forget_gone`]);
//! - a view that closes or loads again has its watches stopped in their node ([`Watches::drop_views`]).
//!
//! Limits: a node numbers its watches from 1, so two machines can hand out the same id; a change with that id
//! then wakes both views (one reads for nothing). A view that is loaded again watches again by itself; nothing
//! here watches for it.
use std::collections::HashMap;

use crate::node::CallError;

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
        self.0
            .get(id)
            .into_iter()
            .flatten()
            .filter(|(_, n)| !n.gone())
            .map(|(v, _)| v.clone())
            .collect()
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

    /// Drops every watch held by a view `keep` refuses (closed, or loaded again): `(id, view, node)` of those whose
    /// node is still there, to stop them in it.
    pub fn drop_views(&mut self, keep: impl Fn(&str) -> bool) -> Vec<(String, String, N)> {
        let mut dropped = Vec::new();
        self.0.retain(|id, held| {
            held.retain(|(v, n)| {
                let kept = keep(v);
                if !kept && !n.gone() {
                    dropped.push((id.clone(), v.clone(), n.clone()));
                }
                kept
            });
            !held.is_empty()
        });
        dropped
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
    /// The path the call names is not there (the node's code `missing`): an answer a view shows as empty, not a
    /// fault. Logged at debug only. A node from before the code sends none: its missing file stays a [`Self::Fault`].
    Missing,
    /// Anything else: Orrery's own fault, logged as a warning and sent with the error reports.
    Fault,
}

/// What the app adds to an older node's error, so the view's own message carries the fix.
pub const OLDER_FIX: &str = "Orrery's service is from before this update and may not know this view: restart it (Commands › Restart service), then try again";

/// What kind of failure `e` is, from a node that is `older` or not: by its variant, never its words.
pub fn failure(e: &CallError, older: bool) -> Failure {
    match e {
        CallError::Refused { .. } => Failure::Refused,
        CallError::Unsupported(_) => Failure::Unsupported,
        CallError::Away(_) => Failure::Away,
        CallError::Fault {
            code: Some(code), ..
        } if code == orrery_transport::reply::MISSING => Failure::Missing,
        CallError::Fault {
            code: Some(code), ..
        } if matches!(
            code.as_str(),
            orrery_proto::terminal::ASKING | orrery_proto::terminal::MAY_BE_ASKING
        ) =>
        {
            Failure::Refused
        }
        CallError::Fault { .. } if older => Failure::Older,
        CallError::Fault { .. } => Failure::Fault,
    }
}

/// `e` as the view gets it: an older node's error says what to do about it.
pub fn explained(e: CallError, kind: Failure) -> CallError {
    match e {
        CallError::Fault { error, code } if kind == Failure::Older => CallError::Fault {
            error: format!("{OLDER_FIX} ({error})"),
            code,
        },
        e => e,
    }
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
        assert_eq!(
            w.release("w-2", "changes:panel").map(|n| n.1),
            Some(2),
            "the node that answered the watch"
        );
        assert!(w.release("w-2", "changes:panel").is_none(), "released once");
        assert!(
            w.release("w-1", "changes:panel").is_none(),
            "another view's watch is not this view's to stop"
        );
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn a_node_that_went_away_takes_its_watches_with_it() {
        let mut w = Watches::default();
        let (old, new) = (node(1), node(2));
        w.hold("w-6", "files:tree", old.clone());
        w.hold("w-7", "changes:panel", new);
        old.0.set(true);
        assert!(
            w.views("w-6").is_empty(),
            "no change comes from a node that is gone"
        );
        assert!(
            w.release("w-6", "files:tree").is_none(),
            "nothing to tell: answered here, no error"
        );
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

    /// Audit 2026-12-17 P9: a closed view's watches were never stopped in their node.
    #[test]
    fn a_closed_views_watches_are_dropped_and_handed_back_to_stop_in_their_node() {
        let mut w = Watches::default();
        let (live, gone) = (node(1), node(2));
        w.hold("w-1", "notes:board@p1", live.clone());
        w.hold("w-2", "notes:board@p1", gone.clone());
        w.hold("w-3", "files:tree", live);
        gone.0.set(true);
        let dropped: Vec<(String, String, u8)> = w
            .drop_views(|v| v == "files:tree")
            .into_iter()
            .map(|(id, v, n)| (id, v, n.1))
            .collect();
        assert_eq!(
            dropped,
            [("w-1".to_owned(), "notes:board@p1".to_owned(), 1)],
            "only the live node is told"
        );
        assert_eq!(
            w.len(),
            1,
            "the closed view's watches are gone, the other view's stay"
        );
        assert_eq!(w.views("w-3"), ["files:tree"]);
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
        let read = |v: serde_json::Value| CallError::read(&v, "view.read");
        let manifest =
            read(json!({ "error": "`files`'s manifest does not load: unknown field `action`" }));
        assert_eq!(
            failure(&read(json!({ "refused": { "why": "no" } })), true),
            Failure::Refused
        );
        assert_eq!(
            failure(&read(json!({ "error": "x", "unsupported": true })), false),
            Failure::Unsupported
        );
        assert_eq!(
            failure(
                &CallError::Away("not connected: the node went away".into()),
                true
            ),
            Failure::Away
        );
        assert_eq!(failure(&manifest, true), Failure::Older);
        assert_eq!(failure(&manifest, false), Failure::Fault);
        for code in ["asking", "may_be_asking"] {
            let asking = read(json!({ "error": "the agent is asking", "code": code }));
            assert_eq!(
                failure(&asking, false),
                Failure::Refused,
                "an answer to a send, not a fault to report"
            );
        }
        let gone =
            read(json!({ "error": "could not read `b.json`: not found", "code": "missing" }));
        assert_eq!(failure(&gone, false), Failure::Missing);
        assert_eq!(
            failure(&gone, true),
            Failure::Missing,
            "a missing file is an answer from an older node too"
        );
        assert_eq!(
            explained(gone.clone(), Failure::Missing),
            gone,
            "the view gets the error and the code unchanged"
        );
        let uncoded = read(
            json!({ "error": "could not read `b.json`: The system cannot find the file specified. (os error 2)" }),
        );
        assert_eq!(
            failure(&uncoded, false),
            Failure::Fault,
            "a node from before the code: as before"
        );
    }

    /// Audit 2026-12-17 A5: before, `Away` was an error that started with "not connected"; reworded, it became a
    /// fault (a warning, an error report), and a fault that happened to start so was taken for a lost node.
    #[test]
    fn a_reworded_message_does_not_change_the_kind() {
        assert_eq!(
            failure(&CallError::Away("the link dropped".into()), false),
            Failure::Away
        );
        assert_eq!(
            failure(&CallError::fault("not connected to the printer"), false),
            Failure::Fault
        );
        let refused = CallError::read(
            &json!({ "error": "not connected", "refused": { "why": "w", "fix": "f" } }),
            "",
        );
        assert_eq!(failure(&refused, true), Failure::Refused);
        let unsupported = CallError::read(
            &json!({ "error": "said otherwise", "code": "unsupported" }),
            "view.read",
        );
        assert_eq!(failure(&unsupported, true), Failure::Unsupported);
    }

    #[test]
    fn an_older_nodes_error_carries_the_fix_and_keeps_its_words() {
        let said = explained(CallError::fault("unknown field `action`"), Failure::Older).wire();
        let text = said["error"].as_str().unwrap();
        assert!(
            text.starts_with(OLDER_FIX) && text.ends_with("(unknown field `action`)"),
            "{text}"
        );
        let fault = CallError::fault("boom");
        assert_eq!(explained(fault.clone(), Failure::Fault), fault);
    }
}
