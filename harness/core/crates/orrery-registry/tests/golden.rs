//! The bytes a signed index had **before** `EntrySource` stopped being a closed
//! enum, kept verbatim.
//!
//! Plan 19 group F opens `EntrySource` up so an index can pin a kind this build
//! has never heard of. The whole change is only safe if the serialisation does
//! not move by a single byte: an index is signed as *text*, and every entry
//! signature covers a line with the source's spelling in it. A field reordered,
//! a key renamed, a sub-table become an inline one — any of those invalidates
//! every index an organisation has already signed and distributed, and the
//! failure shows up on the customer's machine as "bad signature", not here.
//!
//! So the document below is committed as bytes rather than rebuilt from a seed
//! the way `tests/common` builds its fixtures. It was produced by the code as it
//! stood at `c8016f0`, it is signed by the same committed seed the rest of the
//! suite uses, and it is verified here through the real
//! [`orrery_registry::verify::verify_index`] path — not a re-render compared to
//! itself. If this test goes red, the change under it broke somebody's registry.
//!
//! Offline, like everything else in this crate: the key is derived from a seed,
//! and nothing opens a socket.

mod common;

use orrery_registry::index::Index;
use orrery_registry::verify::{verify_entry, verify_index};
use orrery_registry::{Keyring, PublicKey};

/// An index signed before the change, byte for byte.
///
/// Three entries, one per kind the closed enum had, because the serialisation
/// of each one is separately load-bearing.
const GOLDEN_INDEX: &str = r#"schema = 1
issued = "2026-09-18T00:00:00Z"
expires = "2026-12-18T00:00:00Z"

[[extension]]
id = "buildgraph"
version = "1.2.0"
sha256 = "abababababababababababababababababababababababababababababababab"
sig = "org-2026:36aa0b0ec8b2d1e7896fa3b94a37380850099da67c62fc3a9da4c496249177782d025307399d223ed241cbbd9c573064f4ac48d5ed6b2c303d86ac6dc7eee60d"
requires = [
    "read($WORKSPACE/**)",
    "spawn(java)",
]

[extension.source]
kind = "crates-io"
name = "orrery-ext-buildgraph"

[[extension]]
id = "lint"
version = "0.3.1"
sha256 = "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd"
sig = "org-2026:145a959d3dde441a13d16e2f9d727715a885816b5772b7f732acf8aca3be7e51746cfcc83607e53ccf07314869f36e8ca073f7c39b6d1a90e647ffce03f1cb04"
requires = [
    "read($WORKSPACE/**)",
    "spawn(java)",
]

[extension.source]
kind = "npm"
name = "@corp/orrery-ext-lint"

[[extension]]
id = "docs"
version = "2.0.0"
sha256 = "efefefefefefefefefefefefefefefefefefefefefefefefefefefefefefefef"
sig = "org-2026:fcd0eeb07d82b558e09ed9b1526208b921946136698f2028242117fe29b1b2c3840f5c19994ac1e2093c91ae03ad4c12d240c8c1b47f04f7cd2e5cdd10890f04"
requires = [
    "read($WORKSPACE/**)",
    "spawn(java)",
]

[extension.source]
kind = "url"
url = "https://mirror.corp.internal/orrery-ext-docs-2.0.0.tar.gz"
"#;

/// The detached signature over exactly those bytes.
const GOLDEN_SIGNATURE: &str = "org-2026:94df34aeec799784e137c465f5bec68189460cacba9c25b1ce57048636fb88464d786708795fbd6e5d3763163cf8ff557bd6fe821a90d16537cc537f354bfe0b";

/// The public half of `common::SEED_CURRENT`, written out so the check does not
/// depend on the signing side agreeing with itself.
const GOLDEN_PUBLIC_KEY: &str = "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c";

/// What each entry's signature actually covers, one line per kind.
///
/// The document signature would survive a change that only moved a field
/// *inside* `source`; an entry signature would not, because the source's
/// one-line spelling is in the signed bytes.
const GOLDEN_SIGNED_BYTES: &[&str] = &[
    "orrery-registry-entry/1\nid=buildgraph\nversion=1.2.0\nsource=crates-io:orrery-ext-buildgraph\nsha256=abababababababababababababababababababababababababababababababab\n",
    "orrery-registry-entry/1\nid=lint\nversion=0.3.1\nsource=npm:@corp/orrery-ext-lint\nsha256=cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd\n",
    "orrery-registry-entry/1\nid=docs\nversion=2.0.0\nsource=url:https://mirror.corp.internal/orrery-ext-docs-2.0.0.tar.gz\nsha256=efefefefefefefefefefefefefefefefefefefefefefefefefefefefefefefef\n",
];

fn golden_keyring() -> Keyring {
    Keyring::new(vec![
        PublicKey::new(
            "org-2026",
            GOLDEN_PUBLIC_KEY,
            "2026-01-01T00:00:00Z",
            "2027-01-01T00:00:00Z",
        )
        .expect("a well-formed key"),
    ])
}

/// The safety net for opening `EntrySource` up: an index signed by the previous
/// build still parses, still re-renders to the same bytes, and still verifies.
#[test]
fn a_signed_index_from_before_still_verifies() {
    let index = Index::parse(GOLDEN_INDEX, "index.toml").expect("the old document still parses");
    let ring = golden_keyring();
    let now = common::now();

    // 1. The document signature, through the real path.
    let key = verify_index(
        &index,
        GOLDEN_INDEX,
        GOLDEN_SIGNATURE,
        &ring,
        &now,
        "index.toml",
        common::INDEX_URL,
    )
    .expect("an index signed before the change still verifies");
    assert_eq!(key, "org-2026");

    // 2. Every entry signature, which covers the source's spelling.
    for (entry, expected) in index.extensions.iter().zip(GOLDEN_SIGNED_BYTES) {
        assert_eq!(
            String::from_utf8(entry.signed_bytes()).expect("utf-8"),
            *expected,
            "the bytes `{}`'s signature covers moved",
            entry.id
        );
        let key = verify_entry(entry, &ring, &now)
            .unwrap_or_else(|e| panic!("`{}` no longer verifies: {e}", entry.id));
        assert_eq!(key, "org-2026");
    }

    // 3. Re-rendering it produces the same bytes, so a build that reads an old
    //    index and writes it back does not invalidate the signature it carries.
    assert_eq!(
        index.to_toml().expect("it renders"),
        GOLDEN_INDEX,
        "the rendering moved: every signed index in the world is now invalid"
    );
}
