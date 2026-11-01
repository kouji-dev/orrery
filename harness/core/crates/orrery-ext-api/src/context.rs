//! The context a pass sends, as an extension sees and shapes it (decision 0080).
//!
//! Core builds the context. A builder chosen with `context = "<name>"` shapes
//! only the history part of each pass, in [`ContextEdit`]s by entry id that the
//! kernel applies after the cache breakpoint and records. A context section is
//! per-pass text after the breakpoint; several compose.
//!
//! Types only: the handlers and their registration come with the registry
//! (plan 40 W2.1).

use orrery_proto::TokenBudget;
use serde::{Deserialize, Serialize};

/// One session entry, by id. A string on the wire: the session store's own id.
pub type EntryId = String;

/// The branch from its last compaction on, as entries, newest last — nothing
/// before the checkpoint. Previews, not bodies: a builder reads a body with
/// `session/read`.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContextView {
    /// The entries, oldest first.
    pub entries: Vec<EntryRef>,
    /// The last entry the builder was shown; only what follows it is new.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<EntryId>,
    /// What history may take this pass.
    pub budget: TokenBudget,
}

impl ContextView {
    /// A view of `entries` under `budget`, never shown before.
    #[must_use]
    pub fn new(entries: Vec<EntryRef>, budget: TokenBudget) -> Self {
        Self {
            entries,
            since: None,
            budget,
        }
    }
}

/// One entry of a [`ContextView`].
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryRef {
    /// Its id.
    pub id: EntryId,
    /// Its kind, as the session store names it: `user`, `assistant`, `tool`.
    pub kind: String,
    /// What it costs the model, estimated.
    pub tokens: u64,
    /// The start of its text.
    pub preview: String,
}

impl EntryRef {
    /// An entry.
    #[must_use]
    pub fn new(
        id: impl Into<EntryId>,
        kind: impl Into<String>,
        tokens: u64,
        preview: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            kind: kind.into(),
            tokens,
            preview: preview.into(),
        }
    }
}

/// One change to what this pass sends. Applied after the cache breakpoint;
/// recorded as a `context.edit` entry.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum ContextEdit {
    /// Leave these entries out.
    Omit {
        /// The entries.
        entries: Vec<EntryId>,
    },
    /// Send this text in place of these entries.
    Replace {
        /// The entries.
        entries: Vec<EntryId>,
        /// What the model is sent instead.
        text: String,
    },
    /// Add a message after this entry.
    Insert {
        /// The entry it follows.
        after: EntryId,
        /// The message.
        text: String,
    },
}

/// What a `context.build` interceptor is handed (decision 0081): the view,
/// and the edits made so far.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContextPass {
    /// The view.
    pub view: ContextView,
    /// The edits the builder and earlier interceptors made.
    #[serde(default)]
    pub edits: Vec<ContextEdit>,
}

impl ContextPass {
    /// A pass over `view` with these edits so far.
    #[must_use]
    pub fn new(view: ContextView, edits: Vec<ContextEdit>) -> Self {
        Self { view, edits }
    }
}

/// A per-pass section of the volatile suffix, as an extension declares it in
/// its offers. Data first: `from_state` names one of the extension's own
/// state keys, read each pass with no call. Otherwise the host asks
/// `context/section` under a short deadline.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextSectionDecl {
    /// Its name, unique within the extension.
    pub name: String,
    /// The state key its text is read from, when it is data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_state: Option<String>,
}

impl ContextSectionDecl {
    /// A section the host asks for with `context/section`.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            from_state: None,
        }
    }

    /// A section read from one of the extension's own state keys.
    #[must_use]
    pub fn from_state(name: impl Into<String>, key: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            from_state: Some(key.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn edits_and_a_pass_round_trip() {
        let view = ContextView::new(
            vec![EntryRef::new("e1", "user", 12, "hello")],
            TokenBudget {
                max: 1000,
                reserve: 0,
            },
        );
        let pass = ContextPass::new(
            view,
            vec![
                ContextEdit::Omit {
                    entries: vec!["e1".into()],
                },
                ContextEdit::Replace {
                    entries: vec!["e2".into()],
                    text: "short".into(),
                },
                ContextEdit::Insert {
                    after: "e3".into(),
                    text: "note".into(),
                },
            ],
        );
        let json = serde_json::to_value(&pass).unwrap();
        assert_eq!(json["edits"][0], json!({ "t": "omit", "entries": ["e1"] }));
        assert!(json["view"].get("since").is_none());
        let back: ContextPass = serde_json::from_value(json).unwrap();
        assert_eq!(back, pass);
    }

    #[test]
    fn a_section_from_state_round_trips_and_a_bare_one_has_none() {
        let decl = ContextSectionDecl::from_state("todo", "items");
        let back: ContextSectionDecl =
            serde_json::from_value(serde_json::to_value(&decl).unwrap()).unwrap();
        assert_eq!(back, decl);
        let bare: ContextSectionDecl = serde_json::from_str(r#"{"name":"clock"}"#).unwrap();
        assert_eq!(bare, ContextSectionDecl::new("clock"));
    }
}
