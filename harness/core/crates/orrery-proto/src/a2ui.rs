//! A2UI v1.0 messages (decision 0122): how an extension or the agent
//! describes UI.
//!
//! A surface is a `createSurface` (flat components with ids, a catalog, a data
//! model), then `updateComponents`, `updateDataModel` and `deleteSurface`. A
//! press comes back as an `action`. Each message is one [`Message`]: its
//! `version` and exactly one of the bodies.
//!
//! Components stay JSON here: the binder (`orrery-bind`) checks them against
//! our catalog ([`crate::catalog::CATALOG_IDS`]) and names the path that
//! failed. Where a surface goes rides in A2UI's own extension slot,
//! `metadata.extensions.dev_getorrery` ([`Placing`]).
//!
//! # Limits
//!
//! - A2UI v1.0 is pinned: another `version` is refused, and moving is a
//!   decision.
//! - `callAgentFunction` (a client asking the owner for a value) is not taken:
//!   only `action` comes back (decision 0122, open question).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The A2UI version every message carries.
pub const A2UI_VERSION: &str = "1.0";

/// Our catalog's id (decision 0123 §1).
pub const CATALOG_ID: &str = "https://getorrery.dev/a2ui/catalog/v1.json";

/// The extension slot our keys ride in (A2UI's naming rule for third parties).
pub const EXTENSION_KEY: &str = "dev_getorrery";

/// The id of a surface's root component.
pub const ROOT: &str = "root";

/// One A2UI message: its version and exactly one body.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    /// Always [`A2UI_VERSION`].
    pub version: String,
    /// A new surface.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create_surface: Option<CreateSurface>,
    /// Components added or replaced, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_components: Option<UpdateComponents>,
    /// A value of the data model set or removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_data_model: Option<UpdateDataModel>,
    /// A surface gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete_surface: Option<DeleteSurface>,
    /// A press, coming back to the owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
}

/// `createSurface`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateSurface {
    /// Its id, unique per owner: the same id replaces.
    pub surface_id: String,
    /// The catalog its components are from.
    pub catalog_id: String,
    /// The components, flat; the one with id `root` is drawn.
    #[serde(default)]
    pub components: Vec<Value>,
    /// Its first data model: one JSON object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_model: Option<Value>,
    /// A2UI's metadata; ours rides in `extensions.dev_getorrery`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
}

/// `updateComponents`: each component replaces the one with its id, or is added.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateComponents {
    /// The surface.
    pub surface_id: String,
    /// The components.
    pub components: Vec<Value>,
}

/// `updateDataModel`: `value` at `path` (a JSON Pointer, `/` or absent for the
/// whole model); no `value` removes what is there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDataModel {
    /// The surface.
    pub surface_id: String,
    /// Where.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// What; absent removes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
}

/// `deleteSurface`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSurface {
    /// The surface.
    pub surface_id: String,
}

/// `action`: what a press sends its owner, its context already resolved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    /// The event's name.
    pub name: String,
    /// The surface it was pressed in.
    pub surface_id: String,
    /// The component pressed.
    pub source_component_id: String,
    /// When, RFC 3339.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    /// The event's context, resolved against the data model as it was then.
    #[serde(default)]
    pub context: Value,
}

/// Where a surface goes and what it is called: `createSurface.metadata
/// .extensions.dev_getorrery` (decision 0122 §5).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Placing {
    /// Where it goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<crate::Placement>,
    /// The label drawn above it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

impl Message {
    /// A message carrying `create`.
    #[must_use]
    pub fn create(create: CreateSurface) -> Self {
        Self {
            version: A2UI_VERSION.to_owned(),
            create_surface: Some(create),
            ..Self::default()
        }
    }

    /// The surface this message is about.
    #[must_use]
    pub fn surface_id(&self) -> Option<&str> {
        if let Some(c) = &self.create_surface {
            return Some(&c.surface_id);
        }
        if let Some(u) = &self.update_components {
            return Some(&u.surface_id);
        }
        if let Some(u) = &self.update_data_model {
            return Some(&u.surface_id);
        }
        if let Some(d) = &self.delete_surface {
            return Some(&d.surface_id);
        }
        self.action.as_ref().map(|a| a.surface_id.as_str())
    }

    /// The version is ours and exactly one body is given.
    ///
    /// # Errors
    ///
    /// What is wrong, and what to send instead.
    pub fn check(&self) -> Result<(), String> {
        if self.version != A2UI_VERSION {
            return Err(format!(
                "A2UI version `{}` is not taken: send `\"version\": \"{A2UI_VERSION}\"`",
                self.version
            ));
        }
        let given = [
            self.create_surface.is_some(),
            self.update_components.is_some(),
            self.update_data_model.is_some(),
            self.delete_surface.is_some(),
            self.action.is_some(),
        ]
        .iter()
        .filter(|g| **g)
        .count();
        match given {
            1 => Ok(()),
            0 => Err("an A2UI message needs one of `createSurface`, `updateComponents`, `updateDataModel` or `deleteSurface`".to_owned()),
            _ => Err("an A2UI message carries one body: send `createSurface`, `updateComponents`, `updateDataModel` and `deleteSurface` as separate messages".to_owned()),
        }
    }
}

impl CreateSurface {
    /// Our keys from `metadata.extensions.dev_getorrery`, or why they do not
    /// read.
    ///
    /// # Errors
    ///
    /// The slot holds something that is not [`Placing`].
    pub fn placing(&self) -> Result<Placing, String> {
        match self
            .metadata
            .as_ref()
            .and_then(|m| m.pointer(&format!("/extensions/{EXTENSION_KEY}")))
        {
            None => Ok(Placing::default()),
            Some(v) => serde_json::from_value(v.clone()).map_err(|e| {
                format!("`metadata.extensions.{EXTENSION_KEY}` does not read ({e}): it holds `place` and `title`")
            }),
        }
    }

    /// The static half a client caches: `{catalogId, components}`.
    #[must_use]
    pub fn structure(&self) -> Value {
        serde_json::json!({ "catalogId": self.catalog_id, "components": self.components })
    }
}

/// `components` merged into a structure's (`{catalogId, components}`): one
/// with an id already there replaces it, a new one is added at the end.
pub fn merge_components(structure: &mut Value, components: &[Value]) {
    let Some(list) = structure
        .get_mut("components")
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    for c in components {
        let id = c.get("id");
        match list.iter_mut().find(|x| x.get("id") == id && id.is_some()) {
            Some(slot) => *slot = c.clone(),
            None => list.push(c.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_message_reads_with_one_body_and_names_its_surface() {
        let m: Message = serde_json::from_value(json!({
            "version": "1.0",
            "createSurface": {
                "surfaceId": "board",
                "catalogId": CATALOG_ID,
                "components": [{"id": "root", "component": "Text", "text": "hi"}],
                "metadata": {"extensions": {"dev_getorrery": {"place": "pane.right", "title": "Board"}}}
            }
        }))
        .unwrap();
        m.check().unwrap();
        assert_eq!(m.surface_id(), Some("board"));
        let p = m.create_surface.as_ref().unwrap().placing().unwrap();
        assert_eq!(p.place, Some(crate::Placement::PaneRight));
        assert_eq!(p.title.as_deref(), Some("Board"));
        let two = Message {
            delete_surface: Some(DeleteSurface {
                surface_id: "x".into(),
            }),
            ..m.clone()
        };
        assert!(two.check().unwrap_err().contains("one body"));
        let old = Message {
            version: "0.9".into(),
            ..m
        };
        assert!(old.check().unwrap_err().contains("\"version\": \"1.0\""));
    }

    #[test]
    fn components_merge_by_id() {
        let mut s = json!({"catalogId": CATALOG_ID, "components": [
            {"id": "root", "component": "Text", "text": "a"},
            {"id": "b", "component": "Text", "text": "b"}
        ]});
        merge_components(
            &mut s,
            &[
                json!({"id": "b", "component": "Badge", "text": "B"}),
                json!({"id": "c", "component": "Text", "text": "c"}),
            ],
        );
        let ids: Vec<_> = s["components"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["component"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["Text", "Badge", "Text"]);
    }
}
