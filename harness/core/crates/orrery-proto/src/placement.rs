//! Where a surface goes on the screen, and who put it there (decisions 0087
//! and 0088).
//!
//! A placed surface is a node of the [`UiDoc`](crate::UiDoc) whose id is a key
//! of `UiDoc::placed`. It hangs under the layout (`pane.left`, `pane.right`)
//! or the dock (`band`), belongs to the session rather than to a turn, and is
//! never sealed: its owner replaces it by id for as long as the session lives.

use serde::{Deserialize, Serialize};

use crate::Surface;

/// Where a surface goes.
#[non_exhaustive]
#[derive(
    Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
pub enum Placement {
    /// In the thread, in order.
    #[default]
    #[serde(rename = "inline")]
    Inline,
    /// One status segment, latest only (what `ui.status` sets).
    #[serde(rename = "footer")]
    Footer,
    /// Rows above the input, under the dock.
    #[serde(rename = "band")]
    Band,
    /// A column left of the thread, from the top of the screen to the footer.
    #[serde(rename = "pane.left")]
    PaneLeft,
    /// A column right of the thread, from the top of the screen to the footer.
    #[serde(rename = "pane.right")]
    PaneRight,
    /// Not drawn. The event still happened and is still in the audit.
    #[serde(rename = "hidden")]
    Hidden,
    /// Under each finished tool row whose tool [`Placed::matches`] names
    /// (decision 0124 §3): a template filled from that row's `/site`. The row
    /// is drawn as always; nothing replaces it.
    #[serde(rename = "after.tool")]
    AfterTool,
    /// Under each answer of the agent, filled from its `/site`.
    #[serde(rename = "after.message")]
    AfterMessage,
}

impl Placement {
    /// Every placement, in the order the decisions list them.
    pub const ALL: [Self; 8] = [
        Self::Inline,
        Self::Footer,
        Self::Band,
        Self::PaneLeft,
        Self::PaneRight,
        Self::Hidden,
        Self::AfterTool,
        Self::AfterMessage,
    ];

    /// Its name on the wire, in config and in a `ui(<placement>)` rule.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Inline => "inline",
            Self::Footer => "footer",
            Self::Band => "band",
            Self::PaneLeft => "pane.left",
            Self::PaneRight => "pane.right",
            Self::Hidden => "hidden",
            Self::AfterTool => "after.tool",
            Self::AfterMessage => "after.message",
        }
    }

    /// The placement a name spells, if any.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == name)
    }

    /// Attached under a host part rather than in a place of its own.
    #[must_use]
    pub const fn is_attached(self) -> bool {
        matches!(self, Self::AfterTool | Self::AfterMessage)
    }
}

impl std::fmt::Display for Placement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How a placed surface is doing.
#[non_exhaustive]
#[derive(
    Copy, Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum PlacedState {
    /// Showing what its owner last sent.
    #[default]
    Live,
    /// Declared by a manifest (`[[provides.placements]]`), its extension not
    /// up yet: drawn as loading rows in the owner's name.
    Loading,
    /// Its extension crashed: drawn dimmed, with the fix
    /// (`/ext restart <id>`).
    Stopped,
}

impl PlacedState {
    fn is_live(&self) -> bool {
        *self == Self::Live
    }
}

/// What the host knows about a placed node beyond the node itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Placed {
    /// The id its owner gave it (`ui.show {id}`); one per owner.
    pub id: String,
    /// Where it is.
    pub placement: Placement,
    /// Who placed it, drawn with it: `ext:<id>`, `agent` or `config`.
    pub owner: String,
    /// A title for its pane or band row, when the owner gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// How it is doing; absent is live.
    #[serde(default, skip_serializing_if = "PlacedState::is_live")]
    pub state: PlacedState,
    /// What a client that cannot draw the node draws instead (decision 0086):
    /// core kinds only, checked when it was sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<Surface>,
    /// `after.tool` only: the tool names it goes under, a name or a glob
    /// (`bash`, `git.*`); absent is every tool.
    #[serde(default, rename = "match", skip_serializing_if = "Option::is_none")]
    pub matches: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placements_spell_as_the_decisions_do() {
        for p in Placement::ALL {
            let json = serde_json::to_value(p).unwrap();
            assert_eq!(json, p.as_str());
            assert_eq!(serde_json::from_value::<Placement>(json).unwrap(), p);
            assert_eq!(Placement::parse(p.as_str()), Some(p));
        }
        assert_eq!(Placement::parse("pane"), None);
    }

    #[test]
    fn a_live_placed_surface_omits_its_state() {
        let placed = Placed {
            id: "ci".into(),
            placement: Placement::PaneRight,
            owner: "ext:ci-watch".into(),
            title: None,
            state: PlacedState::Live,
            fallback: None,
            matches: None,
        };
        let json = serde_json::to_value(&placed).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"id": "ci", "placement": "pane.right", "owner": "ext:ci-watch"})
        );
        let stopped: Placed = serde_json::from_value(serde_json::json!({
            "id": "ci", "placement": "band", "owner": "agent", "state": "stopped"
        }))
        .unwrap();
        assert_eq!(stopped.state, PlacedState::Stopped);
    }
}
