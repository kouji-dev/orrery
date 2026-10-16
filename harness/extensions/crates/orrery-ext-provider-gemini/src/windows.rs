//! How many tokens Gemini's models hold: the catalog a footer's context meter
//! is measured against. Data, like [`crate::prices`]: a window that changed
//! is a one-line edit here. A model not listed has no known window, never a
//! guessed one.
//!
//! Read from each model's `inputTokenLimit` on
//! <https://ai.google.dev/gemini-api/docs/models>, and the Gemini 3 rows from
//! the same field in the models API's own listing (`GET /v1beta/models`).

use orrery_ext_api::def::WindowSheet;

/// Where these windows were read.
pub const SOURCE: &str = "https://ai.google.dev/gemini-api/docs/models";
/// The day they were read.
pub const AS_OF: &str = "2026-10-16";

/// `(model, tokens)`.
const TABLE: &[(&str, u64)] = &[
    ("gemini-2.5-pro", 1_048_576),
    ("gemini-2.5-flash", 1_048_576),
    ("gemini-2.5-flash-lite", 1_048_576),
    ("gemini-3-flash-preview", 1_048_576),
    ("gemini-3.1-flash-lite", 1_048_576),
    ("gemini-3.5-flash", 1_048_576),
    ("gemini-3.5-flash-lite", 1_048_576),
];

/// The sheet this provider declares.
#[must_use]
pub fn sheet() -> WindowSheet {
    TABLE
        .iter()
        .fold(WindowSheet::from(SOURCE, AS_OF), |sheet, &(model, tokens)| {
            sheet.with(model, tokens)
        })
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
        assert_eq!(sheet().window("models/gemini-2.5-pro"), Some(1_048_576));
        assert_eq!(sheet().window("gemini-3.5-flash-lite"), Some(1_048_576));
        assert_eq!(sheet().window("gemini-0-unreleased"), None);
    }
}
