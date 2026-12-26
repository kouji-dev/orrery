//! The tree a view answers: nsh components by name, built as a normal tree and flattened to the world's arena.

use serde_json::{Map, Value};

/// One element of the tree: an nsh component by name, its props, its text, its children and the events it reports.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    kind: String,
    props: Map<String, Value>,
    text: Option<String>,
    children: Vec<Node>,
    on: Vec<(String, String)>,
    key: Option<String>,
}

impl Node {
    /// The component's style, as nsh takes it: `json!({ "flexDirection": "row", "gap": 1 })`.
    #[must_use]
    pub fn style(self, style: Value) -> Self {
        self.prop("style", style)
    }

    /// One prop: `.prop("value", "text")`, `.prop("checked", true)`.
    #[must_use]
    pub fn prop(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.props.insert(name.into(), value.into());
        self
    }

    /// Report `event` (`press`, `change`, `submit`, …) to [`crate::View::handle`] as `handler`.
    #[must_use]
    pub fn on(mut self, event: &str, handler: &str) -> Self {
        self.on.push((event.into(), handler.into()));
        self
    }

    /// A key that stays the same across renders, for rows of a list. Unique among its siblings.
    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Hand this child to its parent as the prop `name` instead of as a child: `Modal`'s `footer`, `Empty`'s
    /// `action`, `Row`'s `trailing`. Several children with one slot arrive together, in order.
    #[must_use]
    pub fn slot(self, name: &str) -> Self {
        self.prop("slot", name)
    }

    /// Its text.
    #[must_use]
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// One more child.
    #[must_use]
    pub fn child(mut self, child: Node) -> Self {
        self.children.push(child);
        self
    }

    /// More children.
    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = Node>) -> Self {
        self.children.extend(children);
        self
    }
}

/// Any component by its nsh name. A name the desktop app does not draw shows its text children and a note saying so.
pub fn el(kind: &str) -> Node {
    Node {
        kind: kind.into(),
        ..Node::default()
    }
}

macro_rules! components {
    ($($(#[$doc:meta])* $f:ident => $kind:literal;)*) => {
        $($(#[$doc])* pub fn $f() -> Node { el($kind) })*
    };
}

components! {
    /// `View`: a box that lays out its children.
    view => "View";
    /// `Scroll`: a box that scrolls.
    scroll => "Scroll";
    /// `List`.
    list => "List";
    /// `Input`: report `change` and `submit`.
    input => "Input";
    /// `Checkbox`: report `change`.
    checkbox => "Checkbox";
    /// `Select`.
    select => "Select";
    /// `Tabs`.
    tabs => "Tabs";
    /// `Tree`.
    tree => "Tree";
    /// `Table`.
    table => "Table";
    /// `Editor`.
    editor => "Editor";
    /// `DiffView`.
    diff_view => "DiffView";
    /// `Progress`.
    progress => "Progress";
}

/// A colour or font token for a style value, as the TypeScript kit names them (`"ok"`, `"er"`, `"d"`, `"panel"`,
/// `"hair"`, `"mono"`, …): `.style(json!({ "color": token("ok") }))`. The desktop app resolves it as it draws, so it
/// follows light and dark; a colour token is no colour with `NO_COLOR`. An unknown name draws nothing and is logged
/// with the names there are.
pub fn token(name: &str) -> String {
    format!("${name}")
}

/// `Text`.
pub fn text(s: impl Into<String>) -> Node {
    el("Text").text(s)
}

/// `Button` with its label: report `press`.
pub fn button(label: impl Into<String>) -> Node {
    el("Button").text(label)
}

/// One element of the arena, as the world's `element`.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    /// The component's name.
    pub kind: String,
    /// Its props as one JSON object.
    pub props: String,
    /// Its text.
    pub text: Option<String>,
    /// Its children, as indices into the arena.
    pub children: Vec<u32>,
    /// (event, handler id).
    pub on: Vec<(String, String)>,
    /// Its key.
    pub key: Option<String>,
}

/// The tree as the world's arena: the root at 0, every node before its children.
pub fn flatten(root: &Node) -> Vec<Element> {
    fn go(n: &Node, out: &mut Vec<Element>) -> u32 {
        let at = out.len();
        out.push(Element {
            kind: n.kind.clone(),
            props: Value::Object(n.props.clone()).to_string(),
            text: n.text.clone(),
            children: Vec::new(),
            on: n.on.clone(),
            key: n.key.clone(),
        });
        let children = n.children.iter().map(|c| go(c, out)).collect();
        out[at].children = children;
        // shortcut: u32 indices; a tree past 4 billion nodes is not a view.
        at as u32
    }
    let mut out = Vec::new();
    go(root, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_root_is_first_and_children_point_into_the_arena() {
        let tree = view()
            .style(json!({ "gap": 1 }))
            .child(text("a"))
            .child(view().child(button("go").on("press", "go").key("g")))
            .child(text("b"));
        let a = flatten(&tree);
        assert_eq!(a.len(), 5);
        assert_eq!(a[0].kind, "View");
        assert_eq!(a[0].props, r#"{"style":{"gap":1}}"#);
        assert_eq!(a[0].children, vec![1, 2, 4]);
        assert_eq!(a[1].text.as_deref(), Some("a"));
        assert_eq!(a[2].children, vec![3]);
        assert_eq!(a[3].kind, "Button");
        assert_eq!(a[3].on, vec![("press".to_owned(), "go".to_owned())]);
        assert_eq!(a[3].key.as_deref(), Some("g"));
        assert_eq!(a[4].text.as_deref(), Some("b"));
    }

    #[test]
    fn props_without_any_are_an_empty_object_and_keep_their_order() {
        assert_eq!(flatten(&list())[0].props, "{}");
        let n = input()
            .prop("value", "x")
            .prop("placeholder", "find")
            .children((0..2).map(|i| text(i.to_string())));
        let a = flatten(&n);
        assert_eq!(a[0].props, r#"{"value":"x","placeholder":"find"}"#);
        assert_eq!(a[0].children, vec![1, 2]);
        assert_eq!(flatten(&el("Sparkline"))[0].kind, "Sparkline");
    }

    #[test]
    fn a_slot_is_a_prop_and_a_token_a_dollar_name() {
        let a = flatten(&el("Modal").child(button("Done").slot("footer")));
        assert_eq!(a[1].props, r#"{"slot":"footer"}"#);
        assert_eq!(token("ok"), "$ok");
        let s = flatten(&text("x").style(json!({ "color": token("er") })));
        assert_eq!(s[0].props, r#"{"style":{"color":"$er"}}"#);
    }
}
