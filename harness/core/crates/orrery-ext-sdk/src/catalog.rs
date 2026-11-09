//! Build an A2UI surface over our catalog in code (decisions 0122, 0123),
//! instead of writing its JSON by hand.
//!
//! A [`Surface`] collects flat components, each with an id; the one with id
//! `root` is drawn. [`c`] makes a component of any catalog name, its props
//! set with [`Comp::prop`] and the structural ones with their own methods.
//! Values are `impl Into<Value>`: a literal, an expression from [`path`],
//! [`call`] or [`text`], or a `json!`. A wrong value is the host's refusal,
//! naming the JSON path.
//!
//! ```
//! use orrery_ext_sdk::catalog::{Surface, c, path, text};
//!
//! let msg = Surface::new("ci")
//!     .title("CI")
//!     .data(serde_json::json!({ "failed": 1, "runs": [{ "name": "lint" }] }))
//!     .component(c("root", "Column").children(["head", "list", "rerun"]))
//!     .component(c("head", "Text").prop("text", text("${/failed} failed")))
//!     .component(c("list", "List").template("row", "/runs"))
//!     .component(c("row", "Text").prop("text", path("name")))
//!     .component(c("rerun", "Button").child("rerun_l").event("rerun", serde_json::json!({})))
//!     .component(c("rerun_l", "Text").prop("text", "Rerun"))
//!     .create();
//! assert_eq!(msg.create_surface.unwrap().components.len(), 6);
//! ```
//!
//! Limits:
//! - Names and props are not checked here: the host checks them against the
//!   catalog (`orrery ext check` does too) and names the JSON path.

use orrery_proto::a2ui::{
    A2UI_VERSION, CATALOG_ID, CreateSurface, EXTENSION_KEY, Message, UpdateComponents,
    UpdateDataModel,
};
use serde_json::{Map, Value, json};

/// `{"@path": p}`: a value read from the data model (relative inside a
/// template, without a leading `/`).
#[must_use]
pub fn path(p: &str) -> Value {
    json!({ "@path": p })
}

/// `{"@call": f, "args": args}`: one of the catalog's functions.
#[must_use]
pub fn call(f: &str, args: Value) -> Value {
    json!({ "@call": f, "args": args })
}

/// Text with values in it: `formatString` over `t` (`${/a}`, `${rel}`).
#[must_use]
pub fn text(t: &str) -> Value {
    call("formatString", json!({ "value": t }))
}

/// One component: its id, its catalog name, its props.
#[derive(Clone, Debug, PartialEq)]
pub struct Comp(Map<String, Value>);

/// A component `name` (`Text`, `Row`, `Button`…) with id `id`.
#[must_use]
pub fn c(id: &str, name: &str) -> Comp {
    let mut m = Map::new();
    m.insert("id".into(), json!(id));
    m.insert("component".into(), json!(name));
    Comp(m)
}

impl Comp {
    /// Set a prop.
    #[must_use]
    pub fn prop(mut self, k: &str, v: impl Into<Value>) -> Self {
        self.0.insert(k.to_owned(), v.into());
        self
    }

    /// Its children, by id.
    #[must_use]
    pub fn children<I: IntoIterator<Item = S>, S: Into<String>>(self, ids: I) -> Self {
        let ids: Vec<String> = ids.into_iter().map(Into::into).collect();
        self.prop("children", json!(ids))
    }

    /// One child, by id (`Card`, `Button`, `Show`).
    #[must_use]
    pub fn child(self, id: &str) -> Self {
        self.prop("child", json!(id))
    }

    /// `component` repeated over the list at `list`.
    #[must_use]
    pub fn template(self, component: &str, list: &str) -> Self {
        self.prop(
            "children",
            json!({ "componentId": component, "path": list }),
        )
    }

    /// Pressing it sends event `name` with `context` (expressions resolved
    /// when pressed).
    #[must_use]
    pub fn event(self, name: &str, context: Value) -> Self {
        self.prop(
            "action",
            json!({ "event": { "name": name, "context": context } }),
        )
    }

    /// Its share of a `Row` or a `Column`.
    #[must_use]
    pub fn weight(self, w: u32) -> Self {
        self.prop("weight", json!(w))
    }
}

impl From<Comp> for Value {
    fn from(c: Comp) -> Self {
        Value::Object(c.0)
    }
}

/// A surface being built.
#[derive(Clone, Debug, Default)]
pub struct Surface {
    id: String,
    components: Vec<Value>,
    data: Option<Value>,
    place: Option<orrery_proto::Placement>,
    title: Option<String>,
}

impl Surface {
    /// A surface `id`; the same id replaces it.
    #[must_use]
    pub fn new(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            ..Self::default()
        }
    }

    /// Add a component.
    #[must_use]
    pub fn component(mut self, comp: Comp) -> Self {
        self.components.push(comp.into());
        self
    }

    /// Its first data model: one JSON object.
    #[must_use]
    pub fn data(mut self, model: Value) -> Self {
        self.data = Some(model);
        self
    }

    /// Where it goes; `pane.right` when not said.
    #[must_use]
    pub fn place(mut self, place: orrery_proto::Placement) -> Self {
        self.place = Some(place);
        self
    }

    /// The label drawn above it.
    #[must_use]
    pub fn title(mut self, title: &str) -> Self {
        self.title = Some(title.to_owned());
        self
    }

    /// `createSurface`, to send with `ui/a2ui`.
    #[must_use]
    pub fn create(self) -> Message {
        let metadata = (self.place.is_some() || self.title.is_some()).then(|| {
            json!({ "extensions": { EXTENSION_KEY: { "place": self.place, "title": self.title } } })
        });
        Message::create(CreateSurface {
            surface_id: self.id,
            catalog_id: CATALOG_ID.to_owned(),
            components: self.components,
            data_model: self.data,
            metadata,
        })
    }

    /// `updateComponents`: these components replace the ones with their ids.
    #[must_use]
    pub fn update(self) -> Message {
        Message {
            version: A2UI_VERSION.to_owned(),
            update_components: Some(UpdateComponents {
                surface_id: self.id,
                components: self.components,
            }),
            ..Message::default()
        }
    }
}

/// `updateDataModel`: `value` at `path` (`/` for the whole) of surface `id`.
#[must_use]
pub fn set(id: &str, path: &str, value: Value) -> Message {
    Message {
        version: A2UI_VERSION.to_owned(),
        update_data_model: Some(UpdateDataModel {
            surface_id: id.to_owned(),
            path: Some(path.to_owned()),
            value: Some(value),
        }),
        ..Message::default()
    }
}
