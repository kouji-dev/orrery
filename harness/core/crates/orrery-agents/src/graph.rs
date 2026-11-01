//! Who waits on whom, and the cycle that would mean nobody ever moves.
//!
//! One graph per run. An edge `a → b` says "a is suspended until b does
//! something": answers an `ask`, goes idle for a `wait_for`, lets go of a lock.
//! An edge that closes a cycle is a deadlock, and every wait on the cycle fails
//! at once, naming it (decision 0011 §2) — rather than the run hanging until
//! the person notices.

use std::collections::{BTreeMap, BTreeSet};

/// The waits of one run.
#[derive(Debug, Default)]
pub struct WaitGraph {
    edges: BTreeMap<String, BTreeSet<String>>,
}

impl WaitGraph {
    /// `waiter` now waits on every one of `targets`.
    ///
    /// # Errors
    ///
    /// The cycle, in order, starting and ending at `waiter`, when one of the
    /// new edges would close one. No edge is added then.
    pub fn wait(&mut self, waiter: &str, targets: &[String]) -> Result<(), Vec<String>> {
        for target in targets {
            if let Some(mut path) = self.path(target, waiter) {
                path.insert(0, waiter.to_owned());
                return Err(path);
            }
        }
        self.edges
            .entry(waiter.to_owned())
            .or_default()
            .extend(targets.iter().cloned());
        Ok(())
    }

    /// `waiter` no longer waits on anything.
    pub fn done(&mut self, waiter: &str) {
        self.edges.remove(waiter);
    }

    /// Whom `waiter` waits on.
    #[must_use]
    pub fn waits_on(&self, waiter: &str) -> Vec<String> {
        self.edges
            .get(waiter)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// A path of edges from `from` to `to`, both ends included.
    fn path(&self, from: &str, to: &str) -> Option<Vec<String>> {
        let mut stack = vec![(from.to_owned(), vec![from.to_owned()])];
        let mut seen = BTreeSet::new();
        while let Some((at, path)) = stack.pop() {
            if at == to {
                return Some(path);
            }
            if !seen.insert(at.clone()) {
                continue;
            }
            for next in self.edges.get(&at).into_iter().flatten() {
                let mut p = path.clone();
                p.push(next.clone());
                stack.push((next.clone(), p));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_chain_is_fine_and_a_cycle_is_named() {
        let mut g = WaitGraph::default();
        g.wait("main", &v(&["sub-1"])).unwrap();
        g.wait("sub-1", &v(&["sub-2"])).unwrap();
        let cycle = g.wait("sub-2", &v(&["main"])).unwrap_err();
        assert_eq!(cycle, v(&["sub-2", "main", "sub-1", "sub-2"]));
        assert!(
            g.waits_on("sub-2").is_empty(),
            "the closing edge was not added"
        );
    }

    #[test]
    fn a_finished_wait_breaks_the_would_be_cycle() {
        let mut g = WaitGraph::default();
        g.wait("a", &v(&["b"])).unwrap();
        g.done("a");
        assert!(g.wait("b", &v(&["a"])).is_ok());
    }

    #[test]
    fn waiting_on_yourself_is_a_cycle_of_one() {
        let mut g = WaitGraph::default();
        assert_eq!(g.wait("a", &v(&["a"])).unwrap_err(), v(&["a", "a"]));
    }
}
