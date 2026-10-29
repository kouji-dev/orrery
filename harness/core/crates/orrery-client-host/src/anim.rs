//! The animation definitions the host sends (decision 0043).
//!
//! Only the host's own, for now: `orrery`, the mark. It is generated from the
//! design by `harness/clients/conformance/anim/generate.mjs`, checked in under
//! `assets/`, and embedded here; a test fails when the design and the file
//! differ. A client that draws receives each one once, at attach, as the AG-UI
//! `CUSTOM` event [`orrery_agui::ANIM`]; the kernel's json output never does.

use std::sync::{Arc, OnceLock};

use orrery_proto::AnimDef;

/// The checked-in `orrery` definition, as generated.
pub const ORRERY_JSON: &str = include_str!("../assets/orrery.anim.json");

/// The definitions the host sends to a client that draws.
///
/// # Panics
///
/// If the embedded definition does not parse or is incomplete: a build bug the
/// host's own tests catch, never a runtime condition.
#[must_use]
pub fn builtin() -> &'static [Arc<AnimDef>] {
    static DEFS: OnceLock<Vec<Arc<AnimDef>>> = OnceLock::new();
    DEFS.get_or_init(|| {
        let def: AnimDef = serde_json::from_str(ORRERY_JSON)
            .expect("assets/orrery.anim.json parses: regenerate it with harness/clients/conformance/anim/generate.mjs");
        if let Err(why) = def.validate() {
            panic!("assets/orrery.anim.json is incomplete: {why}");
        }
        vec![Arc::new(def)]
    })
}
