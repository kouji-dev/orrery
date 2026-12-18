//! The design's three typefaces (`--font-ui` Inter, `--font-mono` JetBrains Mono, `--font-brand` Space Grotesk),
//! built into the binary so nothing ships beside it. Licences: `packaging/THIRD-PARTY-FONTS.md`.

/// The kit's weights only (`fontWeight` in `harness/clients/app/ui/sdk/ui.tsx`), as WOFF2. Space Grotesk is the
/// release's variable font fixed at 600 (fontTools' instancer) as a TTF: the variable file names no 600 instance, so
/// a 600 would resolve to a neighbouring instance.
pub const FONTS: &[(&str, &[u8])] = &[
    (
        "Inter-Regular",
        include_bytes!("../fonts/Inter-Regular.woff2"),
    ),
    (
        "Inter-Medium",
        include_bytes!("../fonts/Inter-Medium.woff2"),
    ),
    (
        "Inter-SemiBold",
        include_bytes!("../fonts/Inter-SemiBold.woff2"),
    ),
    ("Inter-Bold", include_bytes!("../fonts/Inter-Bold.woff2")),
    (
        "JetBrainsMono-Regular",
        include_bytes!("../fonts/JetBrainsMono-Regular.woff2"),
    ),
    (
        "JetBrainsMono-Medium",
        include_bytes!("../fonts/JetBrainsMono-Medium.woff2"),
    ),
    (
        "JetBrainsMono-SemiBold",
        include_bytes!("../fonts/JetBrainsMono-SemiBold.woff2"),
    ),
    (
        "SpaceGrotesk-SemiBold",
        include_bytes!("../fonts/SpaceGrotesk-SemiBold.ttf"),
    ),
];

/// Registers [`FONTS`] for the whole process, before any window: DirectWrite and CoreText keep one collection that
/// every engine searches (the shell's, each view's, the tray's), so every first frame measures with them. A font
/// that fails is logged and its family falls back to the system's, as before.
pub fn register() {
    #[cfg(any(windows, target_os = "macos"))]
    {
        use nsh_core::TextEngine as _;
        #[cfg(windows)]
        let engine = nsh_platform_windows::DWriteTextEngine::default();
        #[cfg(target_os = "macos")]
        let engine = nsh_platform_macos::CoreTextEngine::default();
        for (name, data) in FONTS {
            let result = nsh_core::font_data(data).and_then(|ttf| engine.register_font(&ttf));
            if let Err(e) = result {
                eprintln!(
                    "orrery-desktop: the font {name} did not load ({e}); the system's font draws instead"
                );
            }
        }
    }
}
