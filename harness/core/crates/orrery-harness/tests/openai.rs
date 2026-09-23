//! OpenAI's own extension, as the facade links it: its shipped manifest
//! parses, declares exactly the one id its code contributes, asks for one host
//! and one grant, and the registry can build it by that id.
//!
//! Only with `--features openai`. No request is made.

#![cfg(feature = "openai")]

use orrery_ext_api::NativeExtension;
use orrery_ext_api::manifest::Requirement;
use orrery_ext_api::{ExtensionManifest, def::Endpoint};
use orrery_proto::{Aspect, ContributionKind};

fn manifest() -> ExtensionManifest {
    let ext = orrery_ext_provider_openai::OpenAi;
    ExtensionManifest::from_toml_str(ext.manifest(), ext.manifest_path())
        .expect("the shipped manifest parses")
}

fn asks(manifest: &ExtensionManifest, aspect: Aspect) -> Vec<String> {
    match manifest.requires.get(&aspect) {
        None | Some(Requirement::Unqualified(false)) => Vec::new(),
        Some(Requirement::Unqualified(true)) => vec!["*".to_owned()],
        Some(Requirement::Scoped(scope)) => scope.clone(),
    }
}

#[test]
fn it_declares_exactly_the_one_id_it_contributes() {
    let defs = orrery_ext_provider_openai::OpenAi.providers();
    assert_eq!(
        defs.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(),
        ["openai"]
    );
    let m = manifest();
    let declared: Vec<String> = m
        .contributions()
        .into_iter()
        .filter(|c| c.kind == ContributionKind::Provider)
        .map(|c| c.name)
        .collect();
    assert_eq!(declared, ["openai"]);
    assert_eq!(m.name.as_str(), "openai");
}

#[test]
fn it_asks_for_one_host_and_one_grant() {
    let m = manifest();
    assert_eq!(asks(&m, Aspect::Net), ["https://api.openai.com/**"]);
    assert_eq!(asks(&m, Aspect::Creds), ["openai"]);
}

#[test]
fn the_registry_has_it_with_its_declared_setup() {
    assert!(orrery_harness::features::compiled_providers().contains(&"openai"));
    let def = orrery_harness::features::providers()
        .into_iter()
        .find(|p| p.id == "openai")
        .expect("registered");
    assert_eq!(
        def.endpoint,
        Endpoint::Fixed("https://api.openai.com".to_owned())
    );
    assert!(def.auth.is_some());
}
