//! What Anthropic's models cost (decision 0019), in micro-USD per million
//! tokens: input, output, cached input.
//!
//! Read from <https://platform.claude.com/docs/en/about-claude/pricing> on 2026-09-26; Claude Sonnet 5.5
//! and Claude Haiku 5.5 added 2026-10-23. Cached input is the cache-hit price; cache writes are billed as input. A price that changed is a one-line edit
//! here; until it lands, `[prices."<model>"]` in configuration overrides it.

use orrery_ext_api::def::{LongPrompt, ModelPrice, PriceSheet};

/// Where these prices were read, and when.
pub const SOURCE: &str = "https://platform.claude.com/docs/en/about-claude/pricing";
/// The day they were read.
pub const AS_OF: &str = "2026-10-23";

/// Models priced higher above a prompt length: `(model, over, input, output, cached)`.
/// Claude Haiku 5.5 has two rate cards, split at a 100K-token prompt.
const LONG: &[(&str, u64, u64, u64, Option<u64>)] = &[(
    "claude-haiku-5-5",
    100_000,
    500_000,
    2_500_000,
    Some(50_000),
)];

/// `(model, input, output, cached)`.
/// Each id also prices its dated snapshots (`claude-haiku-4-5-20251001`).
const TABLE: &[(&str, u64, u64, Option<u64>)] = &[
    ("claude-fable-5-1", 10000000, 50000000, Some(250000)),
    ("claude-mythos-5-1", 10000000, 50000000, Some(250000)),
    ("claude-fable-5", 10000000, 50000000, Some(1000000)),
    ("claude-mythos-5", 10000000, 50000000, Some(1000000)),
    ("claude-opus-5-5", 4000000, 20000000, Some(200000)),
    ("claude-opus-5", 5000000, 25000000, Some(500000)),
    ("claude-opus-4-8", 5000000, 25000000, Some(500000)),
    ("claude-opus-4-7", 5000000, 25000000, Some(500000)),
    ("claude-opus-4-6", 5000000, 25000000, Some(500000)),
    ("claude-opus-4-5", 5000000, 25000000, Some(500000)),
    ("claude-opus-4-1", 15000000, 75000000, Some(1500000)),
    ("claude-opus-4", 15000000, 75000000, Some(1500000)),
    ("claude-sonnet-5-5", 2000000, 10000000, Some(200000)),
    ("claude-sonnet-5", 2000000, 10000000, Some(200000)),
    ("claude-sonnet-4-6", 3000000, 15000000, Some(300000)),
    ("claude-sonnet-4-5", 3000000, 15000000, Some(300000)),
    ("claude-sonnet-4", 3000000, 15000000, Some(300000)),
    ("claude-haiku-5-5", 100000, 500000, Some(10000)),
    ("claude-haiku-4-5", 1000000, 5000000, Some(100000)),
    ("claude-3-5-haiku", 800000, 4000000, Some(80000)),
];

/// The sheet this provider declares.
#[must_use]
pub fn sheet() -> PriceSheet {
    let mut sheet = PriceSheet::from(SOURCE, AS_OF);
    for &(model, input, output, cached) in TABLE {
        let price = ModelPrice::new(model, input, output);
        let price = match cached {
            Some(c) => price.cached(c),
            None => price,
        };
        let price = match LONG.iter().find(|l| l.0 == model) {
            Some(&(_, over, input, output, cached)) => price.long(LongPrompt {
                over,
                input,
                output,
                cached,
            }),
            None => price,
        };
        sheet = sheet.with(price.clone());
        // A dated snapshot (`<model>-2025…`) costs what its model does.
        sheet = sheet.with(ModelPrice {
            model: format!("{model}-20*"),
            ..price
        });
    }
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_price_is_positive_and_every_model_is_listed_once() {
        let mut seen = std::collections::BTreeSet::new();
        for &(model, input, output, _) in TABLE {
            assert!(input > 0 && output > 0, "{model}");
            assert!(seen.insert(model), "{model} twice");
        }
        for &(model, ..) in LONG {
            assert!(
                seen.contains(model),
                "{model} has a long rate but no base price"
            );
        }
    }

    /// The current Sonnet and Haiku are priced; Haiku's long prompts cost more.
    #[test]
    fn the_current_models_are_priced() {
        let sheet = sheet();
        let find = |m: &str| sheet.models.iter().find(|p| p.model == m).cloned();
        assert!(find("claude-sonnet-5-5").is_some());
        let haiku = find("claude-haiku-5-5").expect("Claude Haiku 5.5 priced");
        assert_eq!((haiku.input, haiku.output), (100_000, 500_000));
        assert_eq!(
            haiku.long.map(|l| (l.over, l.input, l.output)),
            Some((100_000, 500_000, 2_500_000))
        );
    }
}
