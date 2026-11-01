//! How many tokens OpenAI's models hold: the catalog a footer's context meter
//! is measured against. Data, like [`crate::prices`]: a window that changed
//! is a one-line edit here. A model not listed — the newer families included,
//! until someone reads their pages — has no known window, never a guessed one.
//!
//! Read from each model's page under <https://platform.openai.com/docs/models>.

use orrery_ext_api::def::WindowSheet;

/// Where these windows were read.
pub const SOURCE: &str = "https://platform.openai.com/docs/models";
/// The day they were read.
pub const AS_OF: &str = "2026-10-15";

/// `(model, tokens)`. Each id also covers its dated snapshots.
const TABLE: &[(&str, u64)] = &[
    ("gpt-5", 400_000),
    ("gpt-5-mini", 400_000),
    ("gpt-5-nano", 400_000),
    ("gpt-4.1", 1_047_576),
    ("gpt-4.1-mini", 1_047_576),
    ("gpt-4.1-nano", 1_047_576),
    ("gpt-4o", 128_000),
    ("gpt-4o-mini", 128_000),
    ("o1", 200_000),
    ("o3", 200_000),
    ("o3-mini", 200_000),
    ("o4-mini", 200_000),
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
    fn every_model_is_listed_once_and_an_unlisted_one_is_unknown() {
        let mut seen = std::collections::BTreeSet::new();
        for &(model, tokens) in TABLE {
            assert!(tokens > 0, "{model}");
            assert!(seen.insert(model), "{model} twice");
        }
        let sheet = sheet();
        assert_eq!(sheet.window("gpt-4o-2024-08-06"), Some(128_000));
        assert_eq!(
            sheet.window("gpt-5-mini"),
            Some(400_000),
            "exact, not gpt-5's prefix"
        );
        assert_eq!(sheet.window("gpt-6-sol"), None);
    }
}
