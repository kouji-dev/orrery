//! The screen, as the host declares it (decision 0002).
//!
//! One [`View`] per session owns the [`UiDoc`] — layout, banner, thread,
//! dock, input, footer, the agent's state — and turns every change into the ops a
//! client applies. The harness never draws: it says what is on screen, the
//! [`Publisher`](crate::session::Publisher) puts it on the hub, and every
//! client renders the same document.
//!
//! Each mutation returns the ops it produced, and nothing when nothing
//! changed, so a status set to what it already says costs no frame.

use std::collections::BTreeMap;

use orrery_proto::ui::node_path;
use orrery_proto::{
    AgentState, CommandSpec, InputMode, LayoutMode, Node, NodeId, NodeKind, TurnMeta, UiDoc, UiOp,
};

/// The root: how the screen is laid out.
pub const ROOT: &str = "root";
/// The banner node.
pub const BANNER: &str = "banner";
/// The thread node.
pub const THREAD: &str = "thread";
/// The dock: where a question waits, directly above the input (decision 0004).
pub const DOCK: &str = "dock";
/// The input node.
pub const INPUT: &str = "input";
/// The footer node.
pub const FOOTER: &str = "footer";
/// The agent's state.
pub const STATUS: &str = "status";

/// What the empty input box says when a message can be typed.
pub const PROMPT_PLACEHOLDER: &str = "Type a message, or / for commands";

/// The facts the banner states.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    /// The product's name.
    pub name: String,
    /// Its version.
    pub version: String,
    /// The workspace the session runs in.
    pub workspace: String,
    /// Whether that workspace's own configuration is in force.
    pub trusted: bool,
    /// The model in use, as `provider · model`.
    pub model: Option<String>,
}

/// The host's copy of the screen.
#[derive(Clone, Debug)]
pub struct View {
    doc: UiDoc,
}

fn id(s: &str) -> NodeId {
    NodeId::new(s)
}

impl View {
    /// The screen a session opens on: the banner, an empty thread, the dock
    /// (empty until something asks), the input ready for a message, and the
    /// footer saying the agent is idle.
    #[must_use]
    pub fn new(banner: Banner, commands: Vec<CommandSpec>) -> Self {
        let mut nodes = BTreeMap::new();
        nodes.insert(
            id(ROOT),
            Node::new(NodeKind::Layout {
                mode: LayoutMode::Fullscreen,
            })
            .with_children([id(BANNER), id(THREAD), id(DOCK), id(INPUT), id(FOOTER)]),
        );
        nodes.insert(
            id(BANNER),
            Node::new(NodeKind::Banner {
                name: banner.name,
                version: banner.version,
                logo: Some("orrery".to_owned()),
                workspace: banner.workspace,
                trusted: banner.trusted,
                model: banner.model,
            }),
        );
        nodes.insert(id(THREAD), Node::new(NodeKind::Thread {}));
        nodes.insert(id(DOCK), Node::new(NodeKind::Dock {}));
        nodes.insert(
            id(INPUT),
            Node::new(NodeKind::Input {
                placeholder: PROMPT_PLACEHOLDER.to_owned(),
                mode: InputMode::Prompt,
                commands,
                label: None,
                hint: None,
            }),
        );
        nodes.insert(
            id(FOOTER),
            Node::new(NodeKind::Footer {}).with_children([id(STATUS)]),
        );
        nodes.insert(
            id(STATUS),
            Node::new(NodeKind::Status {
                state: AgentState::Idle,
                title: "ready".to_owned(),
                detail: None,
                since_ms: 0,
            }),
        );
        Self {
            doc: UiDoc {
                root: id(ROOT),
                nodes,
                turns: BTreeMap::new(),
            },
        }
    }

    /// The document as it stands: what a snapshot sends.
    #[must_use]
    pub fn doc(&self) -> &UiDoc {
        &self.doc
    }

    /// Swap one node's kind, keeping its children. Nothing if unchanged.
    fn set(&mut self, node: &str, kind: NodeKind) -> Vec<UiOp> {
        let key = id(node);
        let children = self
            .doc
            .nodes
            .get(&key)
            .map(|n| n.children.clone())
            .unwrap_or_default();
        let next = Node::new(kind).with_children(children);
        if self.doc.nodes.get(&key) == Some(&next) {
            return Vec::new();
        }
        let value = serde_json::to_value(&next).unwrap_or(serde_json::Value::Null);
        self.doc.nodes.insert(key.clone(), next);
        vec![UiOp::Replace {
            path: node_path(&key),
            value,
        }]
    }

    /// The node's kind, to change one field of it.
    fn kind(&self, node: &str) -> Option<NodeKind> {
        self.doc.nodes.get(&id(node)).map(|n| n.kind.clone())
    }

    /// What the agent is doing now. `since_ms` is the hub's clock, so a client
    /// counts the seconds itself.
    pub fn status(
        &mut self,
        state: AgentState,
        title: &str,
        detail: Option<&str>,
        since_ms: u64,
    ) -> Vec<UiOp> {
        // The same state again is not a new state: keep when it began.
        let since_ms = match self.kind(STATUS) {
            Some(NodeKind::Status {
                state: was,
                title: said,
                since_ms: began,
                ..
            }) if was == state && said == title => began,
            _ => since_ms,
        };
        self.set(
            STATUS,
            NodeKind::Status {
                state,
                title: title.to_owned(),
                detail: detail.map(str::to_owned),
                since_ms,
            },
        )
    }

    /// The model the banner names.
    pub fn model(&mut self, model: Option<String>) -> Vec<UiOp> {
        match self.kind(BANNER) {
            Some(NodeKind::Banner {
                name,
                version,
                logo,
                workspace,
                trusted,
                ..
            }) => self.set(
                BANNER,
                NodeKind::Banner {
                    name,
                    version,
                    logo,
                    workspace,
                    trusted,
                    model,
                },
            ),
            _ => Vec::new(),
        }
    }

    /// What the input box is for, and what it says while empty. No label and
    /// no hint: see [`View::input_labelled`].
    pub fn input(&mut self, mode: InputMode, placeholder: &str) -> Vec<UiOp> {
        self.input_labelled(mode, placeholder, None, None)
    }

    /// The same, saying what is being typed — `label`, drawn in the box
    /// before the value — and what to do — `hint`, a line under the box
    /// (decision 0004).
    pub fn input_labelled(
        &mut self,
        mode: InputMode,
        placeholder: &str,
        label: Option<&str>,
        hint: Option<&str>,
    ) -> Vec<UiOp> {
        match self.kind(INPUT) {
            Some(NodeKind::Input { commands, .. }) => self.set(
                INPUT,
                NodeKind::Input {
                    placeholder: placeholder.to_owned(),
                    mode,
                    commands,
                    label: label.map(str::to_owned),
                    hint: hint.map(str::to_owned),
                },
            ),
            _ => Vec::new(),
        }
    }

    /// Put a node in the thread, after what is there: the node, then its id
    /// among the thread's children. A node already there is swapped in place.
    pub fn notice(&mut self, node: &str, value: Node) -> Vec<UiOp> {
        let key = id(node);
        let json = serde_json::to_value(&value).unwrap_or(serde_json::Value::Null);
        let known = self.doc.nodes.insert(key.clone(), value).is_some();
        let mut ops = vec![UiOp::Add {
            path: node_path(&key),
            value: json,
        }];
        if known {
            return ops;
        }
        let thread = self
            .doc
            .nodes
            .get_mut(&id(THREAD))
            .expect("every screen has a thread");
        // An empty child list is not on the wire at all, so the first child
        // brings the list with it.
        ops.push(if thread.children.is_empty() {
            UiOp::Add {
                path: format!("{}/children", node_path(&id(THREAD))),
                value: serde_json::json!([node]),
            }
        } else {
            UiOp::Add {
                path: format!("{}/children/-", node_path(&id(THREAD))),
                value: serde_json::json!(node),
            }
        });
        thread.children.push(key);
        ops
    }

    /// Take a notice out of the thread: out of the children, then the node.
    pub fn drop_notice(&mut self, node: &str) -> Vec<UiOp> {
        let key = id(node);
        if self.doc.nodes.remove(&key).is_none() {
            return Vec::new();
        }
        let thread = self
            .doc
            .nodes
            .get_mut(&id(THREAD))
            .expect("every screen has a thread");
        let mut ops = Vec::new();
        if let Some(at) = thread.children.iter().position(|c| c == &key) {
            thread.children.remove(at);
            ops.push(UiOp::Remove {
                path: format!("{}/children/{at}", node_path(&id(THREAD))),
            });
        }
        ops.push(UiOp::Remove {
            path: node_path(&key),
        });
        ops
    }

    /// Back to taking a message: no label, no hint.
    pub fn input_prompt(&mut self) -> Vec<UiOp> {
        self.input(InputMode::Prompt, PROMPT_PLACEHOLDER)
    }

    /// The line a turn was started by, echoed above it.
    pub fn echo(&mut self, turn: &str, line: &str) -> Vec<UiOp> {
        let meta = TurnMeta {
            echo: Some(line.to_owned()),
        };
        let first = self.doc.turns.is_empty();
        self.doc.turns.insert(turn.to_owned(), meta.clone());
        let meta = serde_json::to_value(&meta).unwrap_or(serde_json::Value::Null);
        // An empty `turns` is not on the wire at all, so the first one brings
        // the map with it.
        if first {
            vec![UiOp::Add {
                path: "/turns".to_owned(),
                value: serde_json::json!({ turn: meta }),
            }]
        } else {
            vec![UiOp::Add {
                path: format!("/turns/{}", orrery_proto::ui::escape(turn)),
                value: meta,
            }]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> View {
        View::new(
            Banner {
                name: "Orrery".into(),
                version: "0.1.0".into(),
                workspace: "~/w".into(),
                trusted: true,
                model: None,
            },
            vec![CommandSpec {
                name: "/model".into(),
                args: String::new(),
                summary: "pick a model".into(),
            }],
        )
    }

    /// Apply ops the way a client does, to prove the host's copy and the
    /// client's agree.
    fn client_copy(view: &View, ops: &[UiOp], mut doc: serde_json::Value) -> serde_json::Value {
        for op in ops {
            let wire = match op {
                UiOp::Add { path, value } => orrery_agui::PatchOp::Add {
                    path: path.clone(),
                    value: value.clone(),
                },
                UiOp::Replace { path, value } => orrery_agui::PatchOp::Replace {
                    path: path.clone(),
                    value: value.clone(),
                },
                UiOp::Remove { path } => orrery_agui::PatchOp::Remove { path: path.clone() },
                _ => unreachable!(),
            };
            orrery_agui::apply_patch(&mut doc, &wire, op.path()).expect("applies");
        }
        assert_eq!(doc, serde_json::to_value(view.doc()).unwrap());
        doc
    }

    #[test]
    fn a_session_opens_on_the_whole_screen() {
        let v = view();
        v.doc().validate().expect("a well-formed screen");
        let json = serde_json::to_value(v.doc()).unwrap();
        assert_eq!(
            json["nodes"]["root"]["children"],
            serde_json::json!(["banner", "thread", "dock", "input", "footer"]),
            "the dock sits between the thread and the input (decision 0004)"
        );
        assert_eq!(json["nodes"]["dock"]["type"], "dock");
        assert_eq!(json["nodes"]["status"]["state"], "idle");
        assert_eq!(json["nodes"]["input"]["commands"][0]["name"], "/model");
    }

    #[test]
    fn a_change_is_one_op_and_no_change_is_none() {
        let mut v = view();
        let base = serde_json::to_value(v.doc()).unwrap();
        let ops = v.status(AgentState::Thinking, "thinking", Some("esc to interrupt"), 10);
        assert_eq!(ops.len(), 1);
        let base = client_copy(&v, &ops, base);
        assert!(
            v.status(AgentState::Thinking, "thinking", Some("esc to interrupt"), 99).is_empty(),
            "the same state again is not a frame"
        );
        let ops = v.model(Some("localco · small-1".into()));
        let base = client_copy(&v, &ops, base);
        let ops = v.input_labelled(
            InputMode::Secret,
            "paste the key",
            Some("Example API key"),
            Some("paste the key · enter to save · esc cancel"),
        );
        assert_eq!(ops.len(), 1);
        let base = client_copy(&v, &ops, base);
        let Some(NodeKind::Input { label, hint, .. }) = v.kind(INPUT) else {
            panic!("an input");
        };
        assert_eq!(label.as_deref(), Some("Example API key"));
        assert!(hint.is_some());
        let ops = v.input_prompt();
        let base = client_copy(&v, &ops, base);
        assert!(
            matches!(v.kind(INPUT), Some(NodeKind::Input { label: None, hint: None, .. })),
            "back to a message, the label and hint go"
        );
        let mut ops = v.echo("run-1", "hello");
        ops.extend(v.echo("run-2", "again"));
        client_copy(&v, &ops, base);
    }

    #[test]
    fn a_notice_goes_into_the_thread_and_out_again() {
        let mut v = view();
        let base = serde_json::to_value(v.doc()).unwrap();
        let pick = Node::new(NodeKind::List {
            items: Vec::new(),
            selected: None,
            action: Some(orrery_proto::ActionId::new("select")),
        });
        let ops = v.notice("pick", pick.clone());
        let base = client_copy(&v, &ops, base);
        let ops = v.notice("pick-2", pick);
        let base = client_copy(&v, &ops, base);
        assert_eq!(v.doc().nodes[&id(THREAD)].children, [id("pick"), id("pick-2")]);
        v.doc().validate().expect("still a tree");
        let ops = v.drop_notice("pick");
        client_copy(&v, &ops, base);
        assert_eq!(v.doc().nodes[&id(THREAD)].children, [id("pick-2")]);
        assert!(v.drop_notice("pick").is_empty(), "gone is gone");
    }

    #[test]
    fn a_state_keeps_when_it_began_until_it_changes() {
        let mut v = view();
        v.status(AgentState::Executing, "running  shell", None, 100);
        v.status(AgentState::Executing, "running  shell", Some("dir"), 900);
        let Some(NodeKind::Status { since_ms, .. }) = v.kind(STATUS) else {
            panic!("a status");
        };
        assert_eq!(since_ms, 100, "the same state, re-said, still began at 100");
        v.status(AgentState::Thinking, "thinking", None, 1000);
        let Some(NodeKind::Status { since_ms, .. }) = v.kind(STATUS) else {
            panic!("a status");
        };
        assert_eq!(since_ms, 1000);
    }
}
