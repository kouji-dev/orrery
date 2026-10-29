//! How many tokens Anthropic's models hold: the catalog a footer's context
//! meter is measured against. Data, like [`crate::prices`]: a window that
//! changed is a one-line edit here. A model not listed has no known window.
//!
//! Each window is the one **this provider's requests get**: it sends no
//! long-context beta, so a model that reaches 1M only behind one (Sonnet 4 and
//! 4.5) is listed at its standard 200K, and a live listing never raises it.
//!
//! Read from the Models API's `max_input_tokens` and the models overview,
//! <https://platform.claude.com/docs/en/about-claude/models/overview>, on
//! 2026-10-06.

use orrery_ext_api::def::WindowSheet;

/// Where these windows were read.
pub const SOURCE: &str = "https://platform.claude.com/docs/en/about-claude/models/overview";
/// The day they were read.
pub const AS_OF: &str = "2026-10-06";

/// `(model, tokens)`. Each id also covers its dated snapshots.
const TABLE: &[(&str, u64)] = &[
    ("claude-fable-5-1", 1_000_000),
    ("claude-mythos-5-1", 1_000_000),
    ("claude-fable-5", 1_000_000),
    ("claude-opus-5-5", 1_000_000),
    ("claude-opus-5", 1_000_000),
    ("claude-opus-4-8", 1_000_000),
    ("claude-opus-4-7", 1_000_000),
    ("claude-opus-4-6", 1_000_000),
    ("claude-opus-4-5", 200_000),
    ("claude-opus-4-1", 200_000),
    ("claude-opus-4", 200_000),
    ("claude-sonnet-5-5", 1_000_000),
    ("claude-sonnet-5", 1_000_000),
    ("claude-sonnet-4-6", 1_000_000),
    ("claude-sonnet-4-5", 200_000),
    ("claude-sonnet-4", 200_000),
    ("claude-haiku-5-5", 1_000_000),
    ("claude-haiku-4-5", 200_000),
    ("claude-3-5-haiku", 200_000),
];

/// The sheet this provider declares.
#[must_use]
pub fn sheet() -> WindowSheet {
    TABLE.iter().fold(
        WindowSheet::from(SOURCE, AS_OF),
        |sheet, &(model, tokens)| {
            sheet
                .with(model, tokens)
                .with(format!("{model}-20*"), tokens)
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_is_listed_once_and_a_snapshot_has_its_models_window() {
        let mut seen = std::collections::BTreeSet::new();
        for &(model, tokens) in TABLE {
            assert!(tokens > 0, "{model}");
            assert!(seen.insert(model), "{model} twice");
        }
        let sheet = sheet();
        assert_eq!(sheet.window("claude-haiku-4-5-20251001"), Some(200_000));
        assert_eq!(sheet.window("claude-opus-5-5"), Some(1_000_000));
        assert_eq!(sheet.window("claude-unreleased"), None);
    }
}
