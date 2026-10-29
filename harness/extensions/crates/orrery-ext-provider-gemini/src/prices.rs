//! What Google Gemini's models cost (decision 0019), in micro-USD per million
//! tokens: input, output, cached input.
//!
//! Read from <https://ai.google.dev/gemini-api/docs/pricing> on 2026-09-26. Paid tier, standard; prompts up to 200k tokens (the Pro models cost more
//! above that). Gemini 3.6–3.8 Flash are at their price through 2026-12-31 and
//! double on 2027-01-01. A price that changed is a one-line edit
//! here; until it lands, `[prices."<model>"]` in configuration overrides it.

use orrery_ext_api::def::{ModelPrice, PriceSheet};

/// Where these prices were read, and when.
pub const SOURCE: &str = "https://ai.google.dev/gemini-api/docs/pricing";
/// The day they were read.
pub const AS_OF: &str = "2026-09-26";

/// `(model, input, output, cached)`.
const TABLE: &[(&str, u64, u64, Option<u64>)] = &[
    ("gemini-3.8-flash", 750000, 3750000, Some(75000)),
    ("gemini-3.7-flash", 750000, 3750000, Some(75000)),
    ("gemini-3.6-flash", 750000, 3750000, Some(75000)),
    ("gemini-3.5-flash", 1500000, 9000000, Some(150000)),
    ("gemini-3.5-flash-lite", 300000, 2500000, Some(30000)),
    ("gemini-3.1-flash-lite", 250000, 1500000, Some(25000)),
    ("gemini-3.1-pro-preview", 2000000, 12000000, Some(200000)),
    ("gemini-3-flash-preview", 500000, 3000000, Some(50000)),
    ("gemini-2.5-pro", 1250000, 10000000, Some(125000)),
    ("gemini-2.5-flash", 300000, 2500000, Some(30000)),
    ("gemini-2.5-flash-lite", 100000, 400000, Some(10000)),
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
