//! Plan 36 task 7: the elements ratatui's manifest says it draws are all
//! drawn (decision 0040 §5-6: first-party clients draw everything).
//!
//! A claim is proven against the design's props fixtures: each element the
//! manifest lists is one the cells crate knows and renders from its fixture.

use orrery_cells::el::{ELEMENTS, render};
use orrery_client_ratatui::host::MANIFEST;

/// The ids in `draws = [ … ]`.
fn draws() -> Vec<String> {
    let start = MANIFEST
        .find("draws = [")
        .expect("the manifest declares `draws`");
    let rest = &MANIFEST[start + "draws = [".len()..];
    let end = rest.find(']').expect("the list ends");
    rest[..end]
        .split(',')
        .map(|s| s.trim().trim_matches('"').to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Every Tier 1 element is required (plan 36 scope change, 2026-09-30).
const REQUIRED: &[&str] = &[
    "layout",
    "banner",
    "thread",
    "message",
    "dock",
    "input",
    "footer",
    "status",
    "fullscreen",
    "overlay",
    "consent",
    "trust",
    "toast",
    "retry",
    "update",
    "exit",
    "notify",
    "mode",
];

#[test]
fn ratatui_declares_the_full_set() {
    let drawn = draws();
    for id in REQUIRED {
        assert!(
            drawn.iter().any(|d| d == id),
            "ratatui's manifest lacks `{id}` in draws: {drawn:?}"
        );
    }
}

#[test]
fn every_claim_renders_from_its_fixture() {
    let props =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformance/design/props");
    for id in draws() {
        // `layout` and `fullscreen` are the screen's mode, not an element with props.
        if id == "layout" || id == "fullscreen" || id == "overlay" {
            continue;
        }
        assert!(
            ELEMENTS.contains(&id.as_str()),
            "`{id}` is not an element the cells crate draws"
        );
        let file = props.join(format!("{id}.json"));
        let fixture: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display())),
        )
        .expect("the fixture is JSON");
        render(&id, fixture["base"].clone(), 60, false).unwrap_or_else(|e| {
            panic!("`{id}` is claimed and does not render from its fixture: {e}")
        });
    }
}

/// The host's core set (what a fallback may name) is the cells crate's element
/// list, plus the screen's own `layout`, `fullscreen` and `overlay`, and
/// `agents`: the footer's agent count (decision 0031), drawn by the footer and
/// never an element with props.
#[test]
fn the_core_element_set_is_the_designs() {
    use std::collections::BTreeSet;
    let core: BTreeSet<&str> = orrery_ext_api::elements::CORE
        .iter()
        .copied()
        .filter(|id| !orrery_proto::STRUCTURE_IDS.contains(id))
        .filter(|id| *id != "agents")
        .collect();
    let cells: BTreeSet<&str> = ELEMENTS.iter().copied().collect();
    assert_eq!(
        core, cells,
        "orrery-ext-api::elements::CORE and orrery_cells::el::ELEMENTS drifted"
    );
}
