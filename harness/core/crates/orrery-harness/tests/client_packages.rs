//! Plan 36 task 6: ratatui is a `native` package the facade knows how to link,
//! not a client it registers by hand.
#![cfg(feature = "client-ratatui")]

use orrery_ext_api::ExtensionManifest;
use orrery_ext_api::manifest::{ClientGrant, ClientRole, RuntimeKind};
use orrery_harness::features;

#[test]
fn ratatui_ships_as_a_native_package_declaring_its_client() {
    let packages = features::default_packages();
    let ratatui = packages
        .iter()
        .find(|p| p.name == "ratatui")
        .expect("ratatui is a default package");
    let manifest = ExtensionManifest::from_toml_str(ratatui.manifest, "ratatui/orrery.toml")
        .expect("the shipped manifest parses");
    assert_eq!(manifest.name.to_string(), "ratatui");
    assert_eq!(manifest.runtime, RuntimeKind::Native);
    assert!(manifest.is_client_only(), "a package of clients alone");

    let client = &manifest.provides.clients[0];
    assert_eq!(client.id, "ratatui");
    assert_eq!(client.role, ClientRole::Human);
    for grant in [ClientGrant::Draw, ClientGrant::Consent, ClientGrant::Tty] {
        assert!(manifest.grants.client.contains(&grant), "{grant:?}");
    }
    assert!(
        features::native_client(&client.entry).is_some(),
        "the entry `{}` names a client this build links",
        client.entry
    );
}

#[test]
fn an_entry_nobody_linked_is_not_a_client() {
    assert!(features::native_client("nope").is_none());
}
