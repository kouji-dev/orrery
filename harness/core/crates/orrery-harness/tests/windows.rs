//! The context-window catalog comes from the chosen provider's extension.
//! Here, not in `src/`, because it names the fixture's crate
//! (`wires_not_encodes`: only the composition root may).

#![cfg(feature = "fixture-provider")]

use orrery_harness::ProviderChoice;
use orrery_harness::features::provider_windows;

#[test]
fn the_catalog_is_the_chosen_providers_own() {
    let fixture = provider_windows(&ProviderChoice::Fixture { passes: Vec::new() });
    assert_eq!(
        fixture.window("fixture"),
        Some(orrery_ext_provider_fixture::WINDOW)
    );
    assert_eq!(fixture.window("anything-else"), None);
    let named = provider_windows(&ProviderChoice::Named {
        id: "nobody-registered-this".into(),
        settings: orrery_ext_api::def::ProviderSettings::new(),
    });
    assert_eq!(
        named,
        orrery_ext_api::def::WindowSheet::default(),
        "no extension, no catalog"
    );
}
