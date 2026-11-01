//! What OpenAI's models cost (decision 0019), in micro-USD per million
//! tokens: input, output, cached input.
//!
//! Read from <https://developers.openai.com/api/docs/pricing> on 2026-09-26. Standard tier. A price that changed is a one-line edit
//! here; until it lands, `[prices."<model>"]` in configuration overrides it.

use orrery_ext_api::def::{ModelPrice, PriceSheet};

/// Where these prices were read, and when.
pub const SOURCE: &str = "https://developers.openai.com/api/docs/pricing";
/// The day they were read.
pub const AS_OF: &str = "2026-09-26";

/// `(model, input, output, cached)`.
/// Each id also prices its dated snapshots (`gpt-4o-2024-08-06`).
const TABLE: &[(&str, u64, u64, Option<u64>)] = &[
    ("gpt-6-astra", 10000000, 50000000, Some(1000000)),
    ("gpt-6-sol", 2000000, 10000000, Some(200000)),
    ("gpt-6-luna", 100000, 500000, Some(10000)),
    ("gpt-5.6-sol", 4000000, 20000000, Some(400000)),
    ("gpt-5.6-terra", 2000000, 12000000, Some(200000)),
    ("gpt-5.6-luna", 200000, 1200000, Some(20000)),
    ("gpt-5.5", 5000000, 30000000, Some(500000)),
    ("gpt-5.5-pro", 30000000, 180000000, None),
    ("gpt-5.4", 2500000, 15000000, Some(250000)),
    ("gpt-5.4-mini", 750000, 4500000, Some(75000)),
    ("gpt-5.4-nano", 200000, 1250000, Some(20000)),
    ("gpt-5.4-pro", 30000000, 180000000, None),
    ("gpt-5.2", 1750000, 14000000, Some(175000)),
    ("gpt-5.2-pro", 21000000, 168000000, None),
    ("gpt-5.1", 1250000, 10000000, Some(125000)),
    ("gpt-5", 1250000, 10000000, Some(125000)),
    ("gpt-5-mini", 250000, 2000000, Some(25000)),
    ("gpt-5-nano", 50000, 400000, Some(5000)),
    ("gpt-5-pro", 15000000, 120000000, None),
    ("gpt-4.1", 2000000, 8000000, Some(500000)),
    ("gpt-4.1-mini", 400000, 1600000, Some(100000)),
    ("gpt-4.1-nano", 100000, 400000, Some(25000)),
    ("gpt-4o", 2500000, 10000000, Some(1250000)),
    ("gpt-4o-mini", 150000, 600000, Some(75000)),
    ("o1", 15000000, 60000000, Some(7500000)),
    ("o1-pro", 150000000, 600000000, None),
    ("o3", 2000000, 8000000, Some(500000)),
    ("o3-pro", 20000000, 80000000, None),
    ("o3-mini", 1100000, 4400000, Some(550000)),
    ("o4-mini", 1100000, 4400000, Some(275000)),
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
    }
}
