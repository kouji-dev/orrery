//! The design's three typefaces: built into the app, and named first by the kit's desktop tokens (the terminal's
//! drawing is proven unchanged by `orrery-app`'s headless frames).

use crate::common;

use common::*;
use orrery_desktop::fonts::FONTS;

/// `name` as a font's name table spells it for Windows (UTF-16, big-endian).
fn utf16be(name: &str) -> Vec<u8> {
    name.encode_utf16().flat_map(u16::to_be_bytes).collect()
}

#[test]
fn every_built_in_font_decodes_and_names_its_family() {
    for (file, data) in FONTS {
        let ttf = nsh_core::font_data(data).unwrap_or_else(|e| panic!("{file}: {e}"));
        let family = ["Inter", "JetBrains Mono", "Space Grotesk"]
            .into_iter()
            .find(|f| file.starts_with(&f.replace(' ', "")))
            .unwrap_or_else(|| panic!("{file}: not one of the design's families"));
        let needle = utf16be(family);
        assert!(
            ttf.windows(needle.len()).any(|w| w == needle.as_slice()),
            "{file} does not name {family}"
        );
    }
    assert_eq!(
        FONTS.len(),
        8,
        "Inter 400-700, JetBrains Mono 400-600, Space Grotesk 600"
    );
}

#[test]
fn the_desktop_kit_names_inter_jetbrains_mono_and_space_grotesk_first() {
    let node = Node::new();
    let mut app = start_desktop(&node);
    app.wait_for("text:rrery").unwrap();
    let family = |selector: &str| {
        let style = app.screen().span_style(selector).unwrap();
        (
            style
                .font_family
                .map(|f| f.name().to_string())
                .unwrap_or_default(),
            style.font_weight,
        )
    };
    let (brand, weight) = family("text:rrery");
    assert!(
        brand.starts_with("\"Space Grotesk\""),
        "the wordmark draws in {brand}"
    );
    assert_eq!(weight, 600);
    let (ui, _) = family("text:New session >> nth=0");
    assert!(ui.starts_with("Inter,"), "the UI draws in {ui}");
    let (mono, _) = family("text:v0.30.0");
    assert!(
        mono.starts_with("\"JetBrains Mono\""),
        "the version draws in {mono}"
    );
}
