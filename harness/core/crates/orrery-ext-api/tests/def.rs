//! An extension can contribute a **provider**, not only tools.
//!
//! # The defect these pin
//!
//! `[provides]` has accepted `providers = [...]` since plan 06 and nothing read
//! it. `NativeExtension` had `tools()` and no other contribution method, so of
//! the sixteen kinds a manifest can declare, exactly one could be handed over.
//! `ProviderChoice` in `orrery-harness` therefore had to name every vendor
//! itself, and a third party's provider was always the one the match had no arm
//! for.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task A1.

use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::def::{ProviderCtx, ProviderDef, ProviderSettings};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_proto::{AuthVar, Outcome};
use serde_json::Value;

/// A bundle contributing one provider and no tools at all.
///
/// The shape a provider extension actually has: `tools()` returns nothing, and
/// before this change that made it a bundle which contributed *nothing the host
/// could hold* while its manifest said otherwise.
struct Vendor;

const MANIFEST: &str = r#"
[extension]
api     = "orrery-ext/1"
name    = "vendor"
version = "0.1.0"
runtime = "native"

[provides]
providers = ["vendor"]
"#;

/// Declared by the extension, in its own words and its own variable names.
const VARS: &[AuthVar] = &[
    AuthVar::secret("VENDOR_TOKEN"),
    AuthVar::public("VENDOR_PROJECT", "project"),
];

#[async_trait]
impl NativeExtension for Vendor {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    fn providers(&self) -> Vec<ProviderDef> {
        vec![
            ProviderDef::new(
                "vendor",
                "Vendor's own model",
                Arc::new(|settings: &ProviderSettings, _ctx: &ProviderCtx| {
                    // What a real provider does here is dial something. What
                    // matters to this test is that it is handed the settings
                    // and decides for itself: core supplied no default.
                    Err(orrery_provider::ProviderError::Auth(format!(
                        "asked for model {:?} at {:?}",
                        settings.model(),
                        settings.base_url()
                    )))
                }),
            )
            .with_grant("vendor-cloud")
            .with_vars(VARS),
        ]
    }

    async fn call(&self, tool: &str, _input: Value, _ctx: &CallCtx) -> Result<Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: orrery_proto::ExtId::new("vendor").expect("a valid id"),
            tool: tool.to_owned(),
        })
    }
}

/// A bundle written before any of this existed. It must be unaffected.
struct ToolsOnly;

#[async_trait]
impl NativeExtension for ToolsOnly {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    async fn call(&self, tool: &str, _input: Value, _ctx: &CallCtx) -> Result<Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: orrery_proto::ExtId::new("vendor").expect("a valid id"),
            tool: tool.to_owned(),
        })
    }
}

#[test]
fn a_bundle_can_hand_over_a_provider() {
    let [def] = &Vendor.providers()[..] else {
        panic!("one provider was contributed")
    };
    assert_eq!(def.id, "vendor");
    assert_eq!(def.label, "Vendor's own model");
}

/// The whole point of the seam: every fact core used to hold is declared here.
#[test]
fn the_extension_names_its_own_grant_and_variables() {
    let def = &Vendor.providers()[0];
    // Not derived from the id, and not a convention core imposed.
    assert_eq!(def.grant, "vendor-cloud");
    assert_eq!(def.vars.len(), 2);
    assert_eq!(def.vars[0].name, "VENDOR_TOKEN");
    assert!(def.vars[0].secret);
    // A second part hangs off the same grant rather than inventing another.
    assert_eq!(def.vars[1].grant_name(&def.grant), "vendor-cloud.project");
    // A project id is checkable by eye; redacting it hides a wrong value.
    assert!(!def.vars[1].secret);
}

/// Non-breaking, and that is what the default body is for: an extension
/// written before providers were contributable compiles and contributes none.
#[test]
fn an_older_bundle_contributes_no_providers_and_still_compiles() {
    assert!(ToolsOnly.providers().is_empty());
}

/// Core hands the `[provider]` table over **unread**.
///
/// It does not know what `base_url` means, that ollama listens on 11434, or
/// that a missing model should become some vendor's flagship. Absent is
/// `None`, and the provider decides.
#[test]
fn settings_are_carried_not_interpreted() {
    let empty = ProviderSettings::new();
    assert_eq!(empty.model(), None, "core supplies no default model");
    assert_eq!(empty.base_url(), None, "core supplies no default endpoint");

    let given = ProviderSettings::new()
        .with("model", "vendor-large")
        .with("base_url", "https://vendor.test/v1")
        .with("region", "eu-west-1");
    assert_eq!(given.model(), Some("vendor-large"));
    assert_eq!(given.base_url(), Some("https://vendor.test/v1"));
    // A key core has never heard of survives the trip, because core never
    // looked at it.
    assert_eq!(given.get("region"), Some("eu-west-1"));
}

/// The build closure is the provider's, so its refusal is the provider's words.
#[test]
fn the_provider_decides_what_its_settings_mean() {
    let def = &Vendor.providers()[0];
    let ctx = ProviderCtx::new(Arc::new(orrery_ext_api::creds::MemoryCredStore::default()));
    let settings = ProviderSettings::new().with("model", "vendor-large");

    // `match`, not `expect_err`: the Ok type is `Arc<dyn Provider>`, and a
    // provider deliberately does not implement Debug.
    let Err(error) = (def.build)(&settings, &ctx) else {
        panic!("this fixture always refuses")
    };
    assert!(
        error.to_string().contains("vendor-large"),
        "the provider read its own settings: {error}"
    );
}

/// A grant name is never printed with its value, and neither is the context.
#[test]
fn the_context_does_not_print_what_it_holds() {
    let ctx = ProviderCtx::new(Arc::new(orrery_ext_api::creds::MemoryCredStore::default()));
    let shown = format!("{ctx:?}");
    assert!(
        !shown.contains("creds"),
        "whether a credential is held leaks whether an endpoint is \
         authenticated, which is not this type's to tell: {shown}"
    );
}
