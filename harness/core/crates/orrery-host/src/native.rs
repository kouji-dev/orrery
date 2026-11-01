//! The `native` runtime: a first-party crate compiled in behind a cargo
//! feature.
//!
//! # Why this exists (translation #14)
//!
//! §8 decided the built-in tools ship as a first-party bundle so that no
//! privileged in-kernel path exists. Without a `native` runtime, phase 1 would
//! need exactly that path — a `if tool.starts_with("builtin.")` somewhere,
//! skipping the registry, the policy check, or both. With it, `builtin.read`
//! goes registry → policy → broker like everything else, and the only
//! difference from a community extension is where the code was compiled.
//!
//! What it does **not** have is the process boundary: no fd isolation, no
//! secret isolation. It is still policy-checked and still budgeted. Saying that
//! plainly is the point; hiding it would be the problem.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use orrery_ext_api::def::{GraderDef, ProviderDef, StoreDef};
use orrery_ext_api::runtime::RuntimeDef;
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use orrery_ext_api::{
    CallCtx, ExtensionManifest, HostError, ManifestError, NativeExtension, RuntimeKind, ToolDef,
};
use orrery_proto::{ContributionKind, ExtId, Grant, LoadOutcome, LoadStage, Outcome};
use parking_lot::RwLock;
use serde_json::Value;

use crate::host::ExtensionHost;
use crate::table::failed;

/// The compiled-in extensions this build has.
///
/// The facade fills it behind cargo features: a build without
/// `--features tools-builtin` simply has fewer entries, and nothing else in the
/// system knows the difference.
#[derive(Default)]
pub struct NativeRegistry {
    by_ext: HashMap<ExtId, Registered>,
    broken: Vec<ManifestError>,
}

struct Registered {
    manifest: Arc<ExtensionManifest>,
    code: Arc<dyn NativeExtension>,
}

impl std::fmt::Debug for NativeRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeRegistry")
            .field("extensions", &self.by_ext.len())
            .field("broken", &self.broken.len())
            .finish()
    }
}

impl NativeRegistry {
    /// A registry with nothing compiled in.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a compiled-in extension.
    ///
    /// Its manifest is parsed **here**, by the same parser a third-party
    /// manifest goes through. A bundle whose own `orrery.toml` is wrong is
    /// therefore caught at startup rather than at its first call, and it is
    /// caught by the rule a third party would be held to.
    pub fn register(&mut self, code: Arc<dyn NativeExtension>) {
        match ExtensionManifest::from_toml_str(code.manifest(), code.manifest_path()) {
            Ok(manifest) => {
                self.by_ext.insert(
                    manifest.name.clone(),
                    Registered {
                        manifest: Arc::new(manifest),
                        code,
                    },
                );
            }
            Err(e) => {
                tracing::error!(
                    target: "orrery.host.native",
                    error = %e,
                    "a compiled-in extension's manifest does not parse"
                );
                self.broken.push(e);
            }
        }
    }

    /// The workflow engine the extension with this id contributes (decision
    /// 0009): resolved by id, as a third party's would be.
    #[must_use]
    pub fn workflow_engine(
        &self,
        id: &str,
    ) -> Option<Arc<dyn orrery_ext_api::workflow::WorkflowEngine>> {
        self.by_ext
            .iter()
            .find(|(ext, _)| ext.as_str() == id)
            .and_then(|(_, r)| r.code.workflow_engine())
    }

    /// One contributed provider, by the id configuration names.
    ///
    /// # Why the registry answers this and not `orrery-harness`
    ///
    /// Because the facade's answer was a `match` over vendor names, and a
    /// third party is never in it. Resolving by id here means a provider
    /// compiled in and a provider discovered on disk are found the same way,
    /// which is the whole point: if ours has a shortcut, the shortcut is the
    /// bug.
    #[must_use]
    pub fn provider(&self, id: &str) -> Option<ProviderDef> {
        self.by_ext
            .values()
            .flat_map(|r| r.code.providers())
            .find(|p| p.id == id)
    }

    /// Every contributed provider, sorted by id so a listing is stable.
    ///
    /// This is what `--provider` and the `[provider]` table list when they are
    /// given a name nothing answers to — an error that reflects the build
    /// rather than a list somebody maintained by hand.
    #[must_use]
    pub fn providers(&self) -> Vec<ProviderDef> {
        let mut found: Vec<ProviderDef> = self
            .by_ext
            .values()
            .flat_map(|r| r.code.providers())
            .collect();
        found.sort_by(|a, b| a.id.cmp(&b.id));
        found
    }

    /// Two extensions claiming the same provider id, as
    /// `(id, the extensions claiming it)`.
    ///
    /// Not a silent last-one-wins: which of two `gemini` providers answered a
    /// turn is undebuggable at runtime, and the person who installed the second
    /// one has no way to discover they shadowed the first. The caller reports
    /// this at startup, naming both.
    #[must_use]
    pub fn clashing_providers(&self) -> Vec<(String, Vec<ExtId>)> {
        let mut claims: BTreeMap<String, Vec<ExtId>> = BTreeMap::new();
        for (ext, registered) in &self.by_ext {
            for provider in registered.code.providers() {
                claims.entry(provider.id).or_default().push(ext.clone());
            }
        }
        claims.retain(|_, who| who.len() > 1);
        for who in claims.values_mut() {
            who.sort();
        }
        claims.into_iter().collect()
    }

    /// One contributed session store, by the id configuration names.
    #[must_use]
    pub fn store(&self, id: &str) -> Option<StoreDef> {
        self.by_ext
            .values()
            .flat_map(|r| r.code.stores())
            .find(|s| s.id == id)
    }

    /// Every contributed session store, sorted by id.
    ///
    /// A build with exactly one has a default nobody had to name; a build with
    /// several has to be told which, and this is the list the message prints.
    #[must_use]
    pub fn stores(&self) -> Vec<StoreDef> {
        let mut found: Vec<StoreDef> = self.by_ext.values().flat_map(|r| r.code.stores()).collect();
        found.sort_by(|a, b| a.id.cmp(&b.id));
        found
    }

    /// Every contributed grader, sorted by id.
    ///
    /// Not `grader(id)`: a runner installs the whole set and a suite file
    /// selects by `kind`, so the useful question is "what does this build
    /// have", not "give me this one".
    #[must_use]
    pub fn graders(&self) -> Vec<GraderDef> {
        let mut found: Vec<GraderDef> = self
            .by_ext
            .values()
            .flat_map(|r| r.code.graders())
            .collect();
        found.sort_by(|a, b| a.id.cmp(&b.id));
        found
    }

    /// One contributed runtime, by the name a manifest writes.
    #[must_use]
    pub fn runtime(&self, id: &RuntimeKind) -> Option<RuntimeDef> {
        self.by_ext
            .values()
            .flat_map(|r| r.code.runtimes())
            .find(|d| &d.id == id)
    }

    /// Every contributed runtime, in registration order.
    #[must_use]
    pub fn runtimes(&self) -> Vec<RuntimeDef> {
        self.by_ext
            .values()
            .flat_map(|r| r.code.runtimes())
            .collect()
    }

    /// The manifests that did not parse, in registration order.
    #[must_use]
    pub fn broken(&self) -> &[ManifestError] {
        &self.broken
    }

    /// One compiled-in extension's manifest.
    #[must_use]
    pub fn manifest_of(&self, ext: &ExtId) -> Option<Arc<ExtensionManifest>> {
        self.by_ext.get(ext).map(|r| r.manifest.clone())
    }

    /// Every compiled-in extension's manifest, in no particular order.
    #[must_use]
    pub fn manifests(&self) -> Vec<Arc<ExtensionManifest>> {
        self.by_ext.values().map(|r| r.manifest.clone()).collect()
    }
}

/// What one loaded native extension is, from the host's side.
struct Loaded {
    code: Arc<dyn NativeExtension>,
    tools: Vec<ToolDef>,
    disabled: Vec<String>,
}

/// The host for compiled-in extensions.
pub struct NativeHost {
    registry: NativeRegistry,
    loaded: RwLock<HashMap<ExtId, Arc<Loaded>>>,
    /// Where extensions register what they offer at runtime (decision 0010).
    offers: Option<Arc<orrery_ext_api::offer::ExtRegistry>>,
}

impl std::fmt::Debug for NativeHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeHost")
            .field("registry", &self.registry)
            .field("loaded", &self.loaded.read().len())
            .finish()
    }
}

impl NativeHost {
    /// A host over a set of compiled-in extensions.
    #[must_use]
    pub fn new(registry: NativeRegistry) -> Self {
        Self {
            registry,
            loaded: RwLock::new(HashMap::new()),
            offers: None,
        }
    }

    /// Let each extension register state, actions and commands here when it
    /// loads, with the parameters `[extensions.<id>]` gave it; unloading it
    /// removes them.
    #[must_use]
    pub fn with_offers(mut self, offers: Arc<orrery_ext_api::offer::ExtRegistry>) -> Self {
        self.offers = Some(offers);
        self
    }

    /// One compiled-in extension's manifest, for the table to load.
    #[must_use]
    pub fn manifest_of(&self, ext: &ExtId) -> Option<Arc<ExtensionManifest>> {
        self.registry.manifest_of(ext)
    }

    /// Every compiled-in extension's manifest.
    #[must_use]
    pub fn manifests(&self) -> Vec<Arc<ExtensionManifest>> {
        self.registry.manifests()
    }

    /// The manifests that did not parse.
    #[must_use]
    pub fn broken(&self) -> &[ManifestError] {
        self.registry.broken()
    }
}

#[async_trait]
impl ExtensionHost for NativeHost {
    fn runtime(&self) -> RuntimeKind {
        RuntimeKind::Native
    }

    async fn load(&self, manifest: Arc<ExtensionManifest>, grant: Grant) -> LoadOutcome {
        let started = Instant::now();
        let ext = manifest.name.clone();

        let Some(registered) = self.registry.by_ext.get(&ext) else {
            return failed(
                &ext,
                LoadStage::Link,
                format!(
                    "`{ext}` declares `runtime = \"native\"`, and this build has no \
                     such extension compiled in — check the cargo features"
                ),
            );
        };

        if let Err(e) = registered.code.activate().await {
            return failed(&ext, LoadStage::Activate, e.to_string());
        }
        if let Some(offers) = &self.offers {
            let ctx = if offers.is_declared(ext.as_str()) {
                orrery_ext_api::offer::ExtCtx::new(
                    offers.clone(),
                    ext.as_str(),
                    offers.config_of(ext.as_str()),
                )
            } else {
                orrery_ext_api::offer::ExtCtx::undeclared(offers.clone(), ext.as_str())
            };
            if let Err(e) = registered.code.register(&ctx).await {
                offers.unload(ext.as_str());
                return failed(&ext, LoadStage::Activate, e.to_string());
            }
        }

        let tools = registered.code.tools();
        let mut problems = Vec::new();

        // A collection member that is not there costs exactly itself: the
        // manifest promised it, the code does not have it, and the rest of
        // the extension carries on.
        //
        // One check over every kind this host can hold, rather than a loop
        // per collection. A loop per collection is how `providers` came to be
        // declarable and unreadable for four plans: nobody wrote its arm.
        problems.extend(crate::host::promised_but_absent(
            &manifest,
            &supplied(registered.code.as_ref()),
        ));

        // A tool whose aspect was not granted is disabled rather than broken:
        // it is never offered to the model, so it cannot be called and fail.
        // The same rule, and the same function, a child-process guest goes
        // through.
        let (disabled, ungranted) = crate::host::disabled_by_grant(&tools, &grant);
        problems.extend(ungranted);

        // What it actually contributes: the manifest's list, minus the tools
        // that are not there and the tools that cannot work.
        let live: Vec<String> = tools
            .iter()
            .filter(|t| !disabled.contains(&t.name))
            .map(|t| t.name.clone())
            .collect();
        let contributions: Vec<orrery_proto::Contribution> = manifest
            .contributions()
            .into_iter()
            // A kind outside `CHECKED` is passed through rather than
            // verified: it has no seam yet, and the ones first-party bundles
            // declare today - views, agents, graders, memory, session - are
            // wired directly by `orrery-harness` and do work, so claiming
            // them is true. The bug this replaces was claiming a kind that
            // *nothing* holds, which `CHECKED` catches as each kind gains a
            // supplier.
            .filter(|c| {
                !crate::host::CHECKED.contains(&c.kind)
                    || (c.kind == ContributionKind::Tool && live.contains(&c.name))
            })
            .collect();

        self.loaded.write().insert(
            ext.clone(),
            Arc::new(Loaded {
                code: registered.code.clone(),
                tools,
                disabled,
            }),
        );

        let ms = started.elapsed().as_millis() as u64;
        if problems.is_empty() {
            LoadOutcome::Ok {
                ext,
                contributions,
                ms,
            }
        } else {
            LoadOutcome::Degraded {
                ext,
                contributions,
                ms,
                problems,
            }
        }
    }

    fn tools(&self, ext: &ExtId) -> Vec<ToolDef> {
        self.loaded
            .read()
            .get(ext)
            .map(|l| l.tools.clone())
            .unwrap_or_default()
    }

    fn disabled(&self, ext: &ExtId) -> Vec<String> {
        self.loaded
            .read()
            .get(ext)
            .map(|l| l.disabled.clone())
            .unwrap_or_default()
    }

    async fn call(
        &self,
        ext: &ExtId,
        tool: &str,
        input: Value,
        ctx: CallCtx,
    ) -> Result<Outcome, HostError> {
        let loaded = self.loaded.read().get(ext).cloned();
        let Some(loaded) = loaded else {
            return Err(HostError::NotLoaded { ext: ext.clone() });
        };
        if !loaded.tools.iter().any(|t| t.name == tool) {
            return Err(HostError::NoSuchTool {
                ext: ext.clone(),
                tool: tool.to_owned(),
            });
        }
        loaded.code.call(tool, input, &ctx).await
    }

    async fn unload(&self, ext: &ExtId) -> Result<(), HostError> {
        let loaded = self.loaded.write().remove(ext);
        match loaded {
            Some(loaded) => {
                if let Some(offers) = &self.offers {
                    offers.unload(ext.as_str());
                }
                loaded.code.deactivate().await
            }
            None => Ok(()),
        }
    }

    /// Linked into the kernel: its process is the kernel's.
    fn status(&self) -> Vec<crate::host::ExtStatus> {
        let pid = std::process::id();
        self.loaded
            .read()
            .keys()
            .map(|ext| crate::host::ExtStatus {
                pid: Some(pid),
                ..crate::host::ExtStatus::new(ext.clone(), "native", "linked")
            })
            .collect()
    }
}

/// What this bundle actually handed over, by kind.
///
/// The other half of [`promised_but_absent`](crate::host::promised_but_absent):
/// a kind is only checkable once there is a method to collect it from, and
/// this is where each new one is added as plan 19 opens it.
fn supplied(
    code: &dyn orrery_ext_api::NativeExtension,
) -> HashMap<ContributionKind, BTreeSet<String>> {
    let mut out: HashMap<ContributionKind, BTreeSet<String>> = HashMap::new();
    out.insert(
        ContributionKind::Tool,
        code.tools().into_iter().map(|t| t.name).collect(),
    );
    out.insert(
        ContributionKind::Provider,
        code.providers().into_iter().map(|p| p.id).collect(),
    );
    out
}
