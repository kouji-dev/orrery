//! A load may not claim a contribution nothing holds.
//!
//! # The defect
//!
//! `native.rs` filtered the manifest's contributions with
//!
//! ```text
//! .filter(|c| c.kind != ContributionKind::Tool || live.contains(&c.name))
//! ```
//!
//! — every **non-tool** contribution kept unconditionally. A manifest saying
//! `providers = ["mistral"]` was reported as a live contribution of a loaded
//! extension while nothing in the process could ever ask for it, because
//! `NativeExtension` had no `providers()` to ask. `ext list` printed it, and a
//! turn answered no-such-provider.
//!
//! Same class as `90d25e2` — *"the listing may not claim a guest it never
//! started"* — one layer deeper: this one claims a *contribution* it never
//! held.
//!
//! # Why the check is gated
//!
//! [`CHECKED`] is the set of kinds the host can hold. Verifying every declared
//! kind today would report eight first-party bundles as broken: `views`,
//! `agents`, `graders`, `memory` and `session` are wired directly by
//! `orrery-harness` rather than handed over, and they work. Calling them broken
//! is a different lie in the same place.
//!
//! So a kind joins `CHECKED` when the trait has a method for it **and** every
//! first-party bundle supplies it that way. `Tool` is there now; `Provider`
//! joins at plan 19 task B3.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task A2.

use std::collections::{BTreeSet, HashMap};

use orrery_ext_api::ExtensionManifest;
use orrery_host::host::{CHECKED, promised_but_absent};
use orrery_proto::ContributionKind;

fn manifest(provides: &str) -> ExtensionManifest {
    let src = format!(
        r#"
[extension]
api     = "orrery-ext/1"
name    = "vendor"
version = "0.1.0"
runtime = "native"

[provides]
{provides}
"#
    );
    ExtensionManifest::from_toml_str(&src, "vendor/orrery.toml").expect("the manifest parses")
}

fn supplied(pairs: &[(ContributionKind, &str)]) -> HashMap<ContributionKind, BTreeSet<String>> {
    let mut out: HashMap<ContributionKind, BTreeSet<String>> = HashMap::new();
    for (kind, name) in pairs {
        out.entry(*kind).or_default().insert((*name).to_owned());
    }
    out
}

#[test]
fn a_promised_tool_nobody_supplies_is_reported() {
    let problems = promised_but_absent(
        &manifest(r#"tools = ["impacted", "deps"]"#),
        &supplied(&[(ContributionKind::Tool, "impacted")]),
    );
    let [only] = &problems[..] else {
        panic!("exactly the missing one is reported: {problems:?}")
    };
    assert!(only.contains("deps"), "it names the tool: {only}");
    assert!(only.contains("tool"), "and what kind it was: {only}");
    assert!(
        !only.contains("impacted"),
        "a tool that IS there costs nothing: {only}"
    );
}

#[test]
fn everything_promised_and_supplied_is_silent() {
    assert!(
        promised_but_absent(
            &manifest(r#"tools = ["impacted"]"#),
            &supplied(&[(ContributionKind::Tool, "impacted")]),
        )
        .is_empty()
    );
}

/// The gate, stated as a test so that adding a kind to `CHECKED` without
/// migrating its bundles fails here rather than in somebody's `ext list`.
#[test]
fn a_kind_with_no_seam_is_neither_claimed_nor_blamed() {
    // `views` is declared by `orrery-ext-views-default` and wired directly by
    // `orrery-harness`. It is not in `CHECKED`, so nothing is reported.
    let problems = promised_but_absent(
        &manifest(r#"views = ["assistant.text"]"#),
        &supplied(&[]),
    );
    assert!(
        problems.is_empty(),
        "a kind the host cannot hold must not be reported as missing - it is \
         wired elsewhere and it works: {problems:?}"
    );
    assert!(
        !CHECKED.contains(&ContributionKind::View),
        "if View joins CHECKED, every first-party view bundle must supply its \
         views through the trait first"
    );
}

/// Where the fix actually bites, once `Provider` joins `CHECKED` at task B3.
///
/// Written now, ignored now, so the work that flips the gate has its assertion
/// already waiting rather than having to remember to write one.
#[test]
#[ignore = "Provider joins CHECKED at plan 19 task B3, with the provider bundles"]
fn a_promised_provider_nobody_supplies_is_reported() {
    let problems = promised_but_absent(&manifest(r#"providers = ["mistral"]"#), &supplied(&[]));
    let [only] = &problems[..] else {
        panic!("the unheld provider is reported: {problems:?}")
    };
    assert!(only.contains("mistral"), "{only}");
    assert!(only.contains("provider"), "{only}");
}

/// Every kind in `CHECKED` must have something collecting it, or the check
/// silently reports everything of that kind as missing.
#[test]
fn every_checked_kind_is_one_the_host_collects() {
    for kind in CHECKED {
        assert!(
            matches!(kind, ContributionKind::Tool | ContributionKind::Provider),
            "`{kind:?}` is checked, but `native::supplied` does not collect it, \
             so every extension declaring one would be reported as broken"
        );
    }
}

// ── task A3: resolving a contribution by the id configuration names ─────────

mod registry {
    use std::sync::Arc;

    use async_trait::async_trait;
    use orrery_ext_api::def::{ProviderCtx, ProviderDef, ProviderSettings};
    use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
    use orrery_host::NativeRegistry;
    use serde_json::Value;

    struct Bundle {
        name: &'static str,
        provides: Vec<&'static str>,
    }

    fn refuses() -> orrery_ext_api::def::BuildProvider {
        Arc::new(|_: &ProviderSettings, _: &ProviderCtx| {
            Err(orrery_provider::ProviderError::Auth("a fixture".to_owned()))
        })
    }

    #[async_trait]
    impl NativeExtension for Bundle {
        fn manifest(&self) -> &str {
            // Leaked so the fixture can build its manifest from its own name:
            // one allocation per test bundle, freed when the process ends.
            Box::leak(
                format!(
                    "[extension]\napi = \"orrery-ext/1\"\nname = \"{}\"\n\
                     version = \"0.1.0\"\nruntime = \"native\"\n\n\
                     [provides]\nproviders = [{}]\n",
                    self.name,
                    self.provides
                        .iter()
                        .map(|p| format!("\"{p}\""))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
                .into_boxed_str(),
            )
        }

        fn tools(&self) -> Vec<ToolDef> {
            Vec::new()
        }

        fn providers(&self) -> Vec<ProviderDef> {
            self.provides
                .iter()
                .map(|id| ProviderDef::new(*id, format!("{id} by {}", self.name), refuses()))
                .collect()
        }

        async fn call(
            &self,
            tool: &str,
            _input: Value,
            _ctx: &CallCtx,
        ) -> Result<orrery_proto::Outcome, HostError> {
            Err(HostError::NoSuchTool {
                ext: orrery_proto::ExtId::new(self.name).expect("a valid id"),
                tool: tool.to_owned(),
            })
        }
    }

    fn registry(bundles: &[(&'static str, &[&'static str])]) -> NativeRegistry {
        let mut reg = NativeRegistry::new();
        for (name, provides) in bundles {
            reg.register(Arc::new(Bundle {
                name,
                provides: provides.to_vec(),
            }));
        }
        assert!(reg.broken().is_empty(), "fixture manifests must parse");
        reg
    }

    /// The lookup that replaces the facade's `match` over vendor names.
    #[test]
    fn a_provider_is_found_by_the_id_configuration_names() {
        let reg = registry(&[("vendorco", &["mistral", "mixtral"])]);
        let found = reg.provider("mixtral").expect("it resolves by id");
        assert_eq!(found.id, "mixtral");
        assert_eq!(found.label, "mixtral by vendorco");
    }

    /// One crate contributing several ids is the shape that proves the seam:
    /// `openai-compat` will serve openai-compat, ollama, vllm and gemini.
    #[test]
    fn one_bundle_may_contribute_several_providers() {
        let reg = registry(&[("vendorco", &["mistral", "mixtral"])]);
        let ids: Vec<String> = reg.providers().into_iter().map(|p| p.id).collect();
        assert_eq!(ids, ["mistral", "mixtral"], "sorted, so a listing is stable");
    }

    /// An id nothing answers to resolves to nothing, and the caller lists what
    /// IS registered — an error that reflects the build rather than a hand-kept
    /// list that has already drifted once (`FORMS` never learned `gemini`).
    #[test]
    fn an_unknown_id_resolves_to_nothing() {
        let reg = registry(&[("vendorco", &["mistral"])]);
        assert!(reg.provider("carrier-pigeon").is_none());
        assert_eq!(reg.providers().len(), 1);
    }

    /// Two bundles claiming one id is undebuggable at runtime: the person who
    /// installed the second has no way to discover they shadowed the first.
    #[test]
    fn two_bundles_claiming_one_id_are_reported_naming_both() {
        let reg = registry(&[("vendorco", &["gemini"]), ("otherco", &["gemini", "solo"])]);
        let [(id, who)] = &reg.clashing_providers()[..] else {
            panic!("the clash is reported: {:?}", reg.clashing_providers())
        };
        assert_eq!(id, "gemini");
        assert_eq!(who.len(), 2, "both claimants are named: {who:?}");
        // An id only one bundle claims is not a clash.
        assert!(reg.provider("solo").is_some());
    }

    #[test]
    fn no_clash_is_the_quiet_case() {
        let reg = registry(&[("vendorco", &["mistral"]), ("otherco", &["solo"])]);
        assert!(reg.clashing_providers().is_empty());
    }
}
