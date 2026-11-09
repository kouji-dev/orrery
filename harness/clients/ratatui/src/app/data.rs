//! The `/data` carrier (plan 42 W3.2, decision 0092 §4–§6): the data catalog
//! components bind to, held by this client beside the UI document.
//!
//! A UI snapshot replaces it (its `data` root, or nothing); every `/data` op
//! of a `STATE_DELTA` applies to it with the RFC 6902 rules. After either,
//! each component node is bound again and, when it binds, its data becomes
//! that node's last good data, drawn while a later update is refused.
//! Local view state (focus, tab, open, cursor) is keyed by node id and is not
//! touched, so a redraw keeps it.
//!
//! # Limits
//!
//! - An op whose parent is missing is dropped: the host sends parents first,
//!   and the next snapshot repairs anything lost.
//! - The age of the last good data is redrawn only when something else redraws.

use orrery_agui::{AguiEvent, DATA_KEY, Frame, UI_KEY};
use orrery_cells::catalog::{self, Bound, Data};
use orrery_proto::NodeKind;
use serde_json::Value;

use super::App;

impl App {
    /// Take a frame's `/data`, if it carries any. True when it did.
    pub(super) fn note_data(&mut self, frame: &Frame) -> bool {
        let root = format!("/{DATA_KEY}");
        match &frame.event {
            AguiEvent::StateSnapshot { snapshot } if snapshot.get(UI_KEY).is_some() => {
                let mut fresh = serde_json::Map::new();
                if let Some(d) = snapshot.get(DATA_KEY) {
                    fresh.insert(DATA_KEY.to_owned(), d.clone());
                }
                self.data_root = Value::Object(fresh);
                true
            }
            AguiEvent::StateDelta { delta } => {
                let mut hit = false;
                for op in delta
                    .iter()
                    .filter(|op| op.path() == root || op.path().starts_with(&format!("{root}/")))
                {
                    // A dropped op leaves the last data in place (see Limits).
                    let _ = orrery_agui::apply_patch(&mut self.data_root, op, op.path());
                    hit = true;
                }
                hit
            }
            _ => false,
        }
    }

    /// Bind every component node again; the ones that bind keep this data as
    /// their last good. Nodes that are gone lose theirs.
    pub(super) fn rebind_data(&mut self) {
        let Some(doc) = self.store.ui() else { return };
        self.data_good
            .retain(|id, _| doc.nodes.contains_key(&orrery_proto::NodeId(id.clone())));
        for (id, node) in &doc.nodes {
            let NodeKind::Component { component, data } = &node.kind else {
                continue;
            };
            let values = self.data_root.pointer(data).cloned().unwrap_or(Value::Null);
            if matches!(catalog::bound(doc, component, &values), Bound::Node(_)) {
                self.data_good
                    .insert(id.as_str().to_owned(), (values, self.now_ms));
            }
        }
    }

    /// The carrier as drawing reads it, ages as of now.
    pub(super) fn data_scope(&self) -> Data {
        let good = self
            .data_good
            .iter()
            .map(|(id, (v, at))| {
                (
                    id.clone(),
                    (
                        v.clone(),
                        orrery_cells::from::took(self.now_ms.saturating_sub(*at)),
                    ),
                )
            })
            .collect();
        Data {
            root: self.data_root.clone(),
            good,
        }
    }

    /// A component node's bound tree: its data now, else its last good data.
    pub(super) fn bound_node(
        &self,
        doc: &orrery_proto::UiDoc,
        component: &str,
        data: &str,
        id: &str,
    ) -> Option<orrery_proto::catalog::Node> {
        let now = self.data_root.pointer(data).cloned().unwrap_or(Value::Null);
        // What was typed into its inputs, laid over the model (decision 0122 §4).
        let now = match self.catalog_views.get(id) {
            Some(view) => catalog::overlay(&now, view),
            None => now,
        };
        match catalog::bound(doc, component, &now) {
            Bound::Node(n) => Some(n),
            Bound::Refused(_) => match catalog::bound(doc, component, &self.data_good.get(id)?.0) {
                Bound::Node(n) => Some(n),
                _ => None,
            },
            _ => None,
        }
    }
}
