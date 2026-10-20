//! Decision 0019: the price sheet a provider's extension declares is the
//! table turns are priced with, configuration laid over it.

#![cfg(feature = "openai-compat")]

use orrery_ext_api::def::ProviderSettings;
use orrery_harness::ProviderChoice;
use orrery_harness::features::provider_prices;
use orrery_kernel::PriceTable;
use orrery_proto::Usage;

fn named(id: &str) -> ProviderChoice {
    ProviderChoice::Named {
        id: id.to_owned(),
        settings: ProviderSettings::new(),
    }
}

/// Gemini's own `usageMetadata`, priced by Gemini's sheet.
#[test]
fn gemini_prices_what_its_usage_metadata_reports() {
    let usage = orrery_ext_provider_gemini::map::usage(&serde_json::json!({
        "promptTokenCount": 10_000, "candidatesTokenCount": 2_000,
        "thoughtsTokenCount": 1_000, "cachedContentTokenCount": 4_000
    }));
    let table = provider_prices(&named("gemini"));
    // 6k × $0.50 + 4k × $0.05 + 3k × $3.00, per million.
    assert_eq!(
        table.micro_usd("gemini-3-flash-preview", &usage),
        Some(3_000 + 200 + 9_000)
    );
    assert_eq!(
        table.micro_usd("gemini-9-imaginary", &usage),
        None,
        "unknown is unknown"
    );
}

#[test]
fn a_local_server_is_free_and_a_generic_endpoint_is_unpriced() {
    let usage = Usage {
        input_tokens: 1_000,
        output_tokens: 1_000,
        ..Usage::default()
    };
    assert_eq!(
        provider_prices(&named("ollama")).micro_usd("qwen3:4b", &usage),
        Some(0)
    );
    assert_eq!(
        provider_prices(&named("vllm")).micro_usd("anything", &usage),
        Some(0)
    );
    assert!(
        provider_prices(&named("openai-compat")).is_empty(),
        "could be anyone's gateway"
    );
}

#[test]
fn configuration_overrides_the_sheet() {
    let usage = Usage {
        input_tokens: 1_000_000,
        ..Usage::default()
    };
    let config = PriceTable::empty().with("gemini-3-flash-preview", 100_000, 0);
    let table = provider_prices(&named("gemini")).overlaid(&config);
    assert_eq!(
        table.micro_usd("gemini-3-flash-preview", &usage),
        Some(100_000)
    );
}
