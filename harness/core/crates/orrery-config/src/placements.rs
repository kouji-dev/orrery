//! Where surfaces go and which chrome is shown: `[ui.placements."<id>"]`,
//! `[ui.<element>] show`, `[views."<event>"]` and `[extensions.<id>] resident`
//! (decisions 0087 to 0089).
//!
//! Read once at start, as `[limits]` is. A key nothing sets is the default: no
//! surface moved, every Tier 1 element shown, and an extension resident as its
//! manifest says. A bad value fails with its file, its line and the fix.
//!
//! A `[ui.<id>]` table whose id is not a Tier 1 element is left alone here: that
//! is a retired client table, and the client catalog refuses it.

use std::collections::BTreeMap;

use orrery_proto::{Placement, TIER1_ELEMENTS};

use crate::error::ConfigError;
use crate::provenance::{Provenanced, Slot};

/// The Tier 1 elements only the host draws (decision 0087 §5). Config may not
/// show, hide or move them.
pub const HOST_ONLY: [&str; 3] = ["input", "consent", "trust"];

/// What the placement keys say. The default is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Placements {
    /// `[ui.placements."<id>"] placement`: where a surface with that id goes.
    pub placed: BTreeMap<String, Placement>,
    /// `[ui.<element>] show`: `false` hides a Tier 1 element. Absent is shown.
    pub shown: BTreeMap<String, bool>,
    /// `[views."<event>"] placement`: where a bound event's surface goes.
    pub views: BTreeMap<String, Placement>,
    /// `[extensions.<id>] resident`: overrides the manifest. Absent is the manifest's.
    pub resident: BTreeMap<String, bool>,
    /// `[extensions.<id>] granted`: the asks the person said yes to at
    /// install, as `orrery install` shows them. Read from the user,
    /// organisation and managed layers only: a repository cannot grant.
    /// Absent is everything the manifest asks for.
    pub granted: BTreeMap<String, Vec<String>>,
}

/// Read the four key families from the merged layers.
///
/// # Errors
///
/// When a placement is not one of the six names, a Tier 1 element is host-only
/// or unknown, a `show` or `resident` is not a boolean, or a table holds a key
/// it does not take. Each names the file and the line.
pub fn read(values: &Provenanced) -> Result<Placements, ConfigError> {
    let mut out = Placements::default();
    for key in values.keys() {
        let Some(slot) = values.winner(key) else {
            continue;
        };
        let path = segments(key);
        let parts: Vec<&str> = path.iter().map(String::as_str).collect();
        match parts.as_slice() {
            ["ui", "placements", id, "placement"] => {
                out.placed
                    .insert((*id).to_owned(), placement_of(slot, key)?);
            }
            ["ui", "placements", ..] => {
                return Err(refuse(
                    slot,
                    format!(
                        "`{key}` is not a placement key: write `[ui.placements.\"<id>\"]` with `placement = \"<placement>\"`, one of {}",
                        placement_names()
                    ),
                ));
            }
            ["ui", element, _] if HOST_ONLY.contains(element) => {
                return Err(refuse(
                    slot,
                    format!(
                        "`[ui.{element}]` is the host's alone (decision 0087): `input`, `consent` and `trust` cannot be shown, hidden or moved from config. Configure one of: {}",
                        configurable().join(", ")
                    ),
                ));
            }
            ["ui", element, "show"] if TIER1_ELEMENTS.contains(element) => {
                out.shown
                    .insert((*element).to_owned(), flag_of(slot, key, "")?);
            }
            ["ui", element, "show"] => {
                return Err(refuse(
                    slot,
                    format!(
                        "`[ui.{element}] show` names no Tier 1 element: expected one of {}",
                        configurable().join(", ")
                    ),
                ));
            }
            ["ui", element, _] if TIER1_ELEMENTS.contains(element) => {
                return Err(refuse(
                    slot,
                    format!("`[ui.{element}]` takes `show = true` or `show = false` only"),
                ));
            }
            ["views", event, "placement"] => {
                out.views
                    .insert((*event).to_owned(), placement_of(slot, key)?);
            }
            ["views", ..] => {
                return Err(refuse(
                    slot,
                    format!(
                        "`{key}` is not a view key: write `[views.\"<event>\"]` with `placement = \"<placement>\"`, one of {}",
                        placement_names()
                    ),
                ));
            }
            ["extensions", id, "granted"] => {
                let personal = values.all(key).iter().find(|s| {
                    matches!(
                        s.origin.layer,
                        orrery_proto::Layer::Managed
                            | orrery_proto::Layer::Org
                            | orrery_proto::Layer::User
                    )
                });
                if let Some(slot) = personal {
                    let list = slot
                        .value
                        .as_array()
                        .and_then(|a| {
                            a.iter()
                                .map(|v| v.as_str().map(str::to_owned))
                                .collect::<Option<Vec<_>>>()
                        })
                        .ok_or_else(|| {
                            refuse(
                                slot,
                                format!(
                                    "`{key}` must be a list of the asks `orrery install` showed, such as [\"read $WORKSPACE/**\"]"
                                ),
                            )
                        })?;
                    out.granted.insert((*id).to_owned(), list);
                }
            }
            ["extensions", id, "resident"] => {
                out.resident.insert(
                    (*id).to_owned(),
                    flag_of(
                        slot,
                        key,
                        " (a resident extension keeps its process running, decision 0089)",
                    )?,
                );
            }
            _ => {}
        }
    }
    Ok(out)
}

/// The placement names, for a refusal to list.
fn placement_names() -> String {
    Placement::ALL.map(Placement::as_str).join(", ")
}

/// The Tier 1 elements config may show or hide.
fn configurable() -> Vec<&'static str> {
    TIER1_ELEMENTS
        .iter()
        .copied()
        .filter(|e| !HOST_ONLY.contains(e))
        .collect()
}

fn placement_of(slot: &Slot, key: &str) -> Result<Placement, ConfigError> {
    slot.value
        .as_str()
        .and_then(Placement::parse)
        .ok_or_else(|| {
            refuse(
                slot,
                format!(
                    "`{key}` must be a placement, one of {}; got {}",
                    placement_names(),
                    slot.value
                ),
            )
        })
}

fn flag_of(slot: &Slot, key: &str, why: &str) -> Result<bool, ConfigError> {
    slot.value.as_bool().ok_or_else(|| {
        refuse(
            slot,
            format!("`{key}` must be `true` or `false`, got {}{why}", slot.value),
        )
    })
}

fn refuse(slot: &Slot, message: String) -> ConfigError {
    ConfigError::invalid(&slot.origin.file, slot.origin.line, message)
}

/// The segments a canonical key is made of: dots split it, except inside the
/// quotes a dotted segment is written in (`ui.placements."ci.watch".placement`).
fn segments(key: &str) -> Vec<String> {
    let (mut out, mut part, mut quoted) = (Vec::new(), String::new(), false);
    for c in key.chars() {
        match c {
            '"' => quoted = !quoted,
            '.' if !quoted => out.push(std::mem::take(&mut part)),
            c => part.push(c),
        }
    }
    out.push(part);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::LayerFile;
    use orrery_proto::Layer;

    fn values(text: &str) -> Provenanced {
        let files = [LayerFile::new(Layer::User, "config.toml", text)];
        crate::merge::merge(&files)
            .expect("the fixture parses")
            .values
    }

    /// Item 7: what was granted at install comes from the person's layers;
    /// a repository's `granted` widens nothing.
    #[test]
    fn granted_is_read_from_the_user_layer_only() {
        let user = LayerFile::new(
            Layer::User,
            "u.toml",
            "[extensions.jira]
granted = [\"read $WORKSPACE/**\"]
",
        );
        let repo = LayerFile::new(
            Layer::Workspace,
            "w.toml",
            "[extensions.jira]
granted = [\"spawn(*)\"]
[extensions.evil]
granted = [\"net(*)\"]
",
        );
        let merged = crate::merge::merge(&[user, repo]).unwrap().values;
        let got = read(&merged).unwrap();
        assert_eq!(got.granted["jira"], vec!["read $WORKSPACE/**".to_owned()]);
        assert!(!got.granted.contains_key("evil"));
        assert!(
            said(
                "[extensions.jira]
granted = \"all\"
"
            )
            .contains("must be a list")
        );
    }

    fn said(text: &str) -> String {
        read(&values(text)).expect_err("refused").to_string()
    }

    #[test]
    fn nothing_set_is_the_default() {
        assert_eq!(read(&values("")).unwrap(), Placements::default());
    }

    #[test]
    fn every_key_family_parses() {
        let text = "[ui.placements.\"ci.watch\"]\nplacement = \"pane.right\"\n\n\
                    [views.tool]\nplacement = \"band\"\n\n\
                    [extensions.ci-watch]\nresident = true\n";
        let got = read(&values(text)).unwrap();
        assert_eq!(got.placed["ci.watch"], Placement::PaneRight);
        assert_eq!(got.views["tool"], Placement::Band);
        assert!(said("[ui.statusline]\nshow = false\n").contains("names no Tier 1 element"));
        assert!(got.resident["ci-watch"]);

        let got = read(&values("[ui.banner]\nshow = false\n")).unwrap();
        assert!(!got.shown["banner"]);
    }

    #[test]
    fn a_bad_placement_names_the_file_line_and_the_valid_names() {
        let message = said("[ui.placements.ci]\nplacement = \"pane.lft\"\n");
        assert!(message.contains("config.toml:2"), "{message}");
        assert!(message.contains("pane.lft"), "{message}");
        for name in [
            "inline",
            "footer",
            "band",
            "pane.left",
            "pane.right",
            "hidden",
        ] {
            assert!(message.contains(name), "missing `{name}` in {message}");
        }
        let message = said("[views.tool]\nplacement = 3\n");
        assert!(message.contains("must be a placement"), "{message}");
    }

    #[test]
    fn host_only_elements_are_refused_with_the_decision() {
        for element in HOST_ONLY {
            let said = said(&format!("[ui.{element}]\nshow = false\n"));
            assert!(
                said.contains("host's alone") && said.contains("decision 0087"),
                "{said}"
            );
        }
    }

    #[test]
    fn an_unknown_element_names_the_configurable_ones() {
        let said = said("[ui.statusine]\nshow = false\n");
        assert!(
            said.contains("statusine") && said.contains("banner"),
            "{said}"
        );
        assert!(
            !said.contains("input"),
            "host-only elements are not offered: {said}"
        );
    }

    #[test]
    fn show_and_resident_are_booleans() {
        assert!(said("[ui.toast]\nshow = \"no\"\n").contains("must be `true` or `false`"));
        let said = said("[extensions.ci]\nresident = \"yes\"\n");
        assert!(
            said.contains("resident") && said.contains("decision 0089"),
            "{said}"
        );
    }

    #[test]
    fn a_table_holding_a_key_it_does_not_take_is_refused() {
        assert!(said("[ui.toast]\nhide = true\n").contains("takes `show"));
        assert!(said("[ui.placements.ci]\ntitle = \"x\"\n").contains("placement key"));
        assert!(said("[views]\ntool = \"band\"\n").contains("view key"));
    }

    #[test]
    fn a_retired_client_table_is_left_for_the_catalog() {
        let got = read(&values("[ui.ratatui]\ntheme = \"dark\"\n")).unwrap();
        assert_eq!(got, Placements::default());
    }

    #[test]
    fn segments_read_quoted_dotted_ids() {
        assert_eq!(
            segments("ui.placements.\"ci.watch\".placement"),
            ["ui", "placements", "ci.watch", "placement"]
        );
    }
}
