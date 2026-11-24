//! The crate ships its own copy of `orrery-view.wit`, and `cargo package` is
//! why: `wit_bindgen::generate!` reading `../orrery-wit/wit/` would point outside
//! the crate, which the published tarball does not hold. This test keeps the
//! copy from being a second source of truth: edit
//! `harness/core/crates/orrery-wit/wit/orrery-view.wit`, then copy it here.

#[test]
fn the_vendored_wit_is_the_canonical_file() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |rel: &str| {
        std::fs::read_to_string(dir.join(rel))
            .unwrap_or_else(|e| panic!("{rel}: {e}"))
            .replace("\r\n", "\n")
    };
    assert_eq!(
        read("wit/orrery-view.wit"),
        read("../orrery-wit/wit/orrery-view.wit"),
        "orrery-view/wit/orrery-view.wit has drifted: copy harness/core/crates/orrery-wit/wit/orrery-view.wit over it"
    );
}
