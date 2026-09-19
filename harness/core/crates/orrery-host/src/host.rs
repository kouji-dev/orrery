//! The trait every runtime implements, and the one conversion the boundary
//! needs.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::manifest::covers;
use orrery_ext_api::{CallCtx, ExtensionManifest, HostError, RuntimeKind, ToolDef};
use orrery_proto::{ContributionKind, ExtId, Grant, LoadOutcome, Outcome};
use serde_json::Value;

/// One way of reaching extension code.
///
/// Four runtimes implement this and the table does not know which is which:
/// `native` is compiled in, `node` and `process` are children over JSON-RPC,
/// `wasm` is plan 14. The manifest, the dispatch path and the ledger are the
/// same for all of them, which is the whole reason `native` exists rather than
/// a privileged in-kernel path (translation #14).
#[async_trait]
pub trait ExtensionHost: Send + Sync {
    /// Which runtime this is.
    fn runtime(&self) -> RuntimeKind;

    /// Bring an extension up under a grant, and say how it went.
    ///
    /// Never returns an `Err`: "it did not load" is a reportable state, not a
    /// failure of the caller's call. A host that cannot even try answers
    /// [`LoadOutcome::Failed`] with the stage it got to.
    async fn load(&self, manifest: Arc<ExtensionManifest>, grant: Grant) -> LoadOutcome;

    /// What it actually contributes, after loading. Empty before.
    fn tools(&self, ext: &ExtId) -> Vec<ToolDef>;

    /// Which of its tools cannot work, and are therefore not offered.
    fn disabled(&self, ext: &ExtId) -> Vec<String> {
        let _ = ext;
        Vec::new()
    }

    /// Run one of its tools.
    ///
    /// A refusal is `Ok(Outcome::Denied)`; an extension that is gone is
    /// `Ok(Outcome::Unloaded)`. `Err` is for the harness itself breaking.
    async fn call(
        &self,
        ext: &ExtId,
        tool: &str,
        input: Value,
        ctx: CallCtx,
    ) -> Result<Outcome, HostError>;

    /// Take it down. Live: the session does not restart.
    async fn unload(&self, ext: &ExtId) -> Result<(), HostError>;
}

/// The registry's ceiling, as an extension sees it.
///
/// One function, because there is one boundary. See
/// [`orrery_ext_api::ToolBudget`] for why there are two types at all.
#[must_use]
pub fn ceiling_of(budget: orrery_tools::ToolBudget) -> orrery_ext_api::ToolBudget {
    orrery_ext_api::ToolBudget {
        wall_clock_ms: budget.wall_clock_ms,
        output_bytes: budget.output_bytes,
        memory_bytes: budget.memory_bytes,
    }
}

/// Which of these tools cannot work under this grant, and why.
///
/// Returns the disabled names and the ledger lines that explain them. One
/// function rather than one per runtime: "is this granted" answered twice would
/// agree right up until the day it did not, and the day it did not, a `native`
/// tool would be offered where a `node` one was hidden.
#[must_use]
pub fn disabled_by_grant(tools: &[ToolDef], grant: &Grant) -> (Vec<String>, Vec<String>) {
    let mut disabled = Vec::new();
    let mut problems = Vec::new();
    for tool in tools {
        let ungranted: Vec<&'static str> = tool
            .requires
            .iter()
            .filter(|aspect| !covers(&grant.capabilities, **aspect, None))
            .map(|aspect| orrery_ext_api::broker::aspect_name(*aspect))
            .collect();
        if !ungranted.is_empty() {
            problems.push(format!(
                "tool `{name}` is disabled: no `{missing}` grant",
                name = tool.name,
                missing = ungranted.join("`, no `")
            ));
            disabled.push(tool.name.clone());
        }
    }
    (disabled, problems)
}

/// The same, the other way, for a ceiling a manifest declared.
#[must_use]
pub fn budget_of(ceiling: orrery_ext_api::ToolBudget) -> orrery_tools::ToolBudget {
    orrery_tools::ToolBudget {
        wall_clock_ms: ceiling.wall_clock_ms,
        output_bytes: ceiling.output_bytes,
        memory_bytes: ceiling.memory_bytes,
    }
}

/// The contribution kinds a host can actually **hold**, and therefore the only
/// ones it may hold a manifest to.
///
/// # Why this is a list and not "all of them"
///
/// `[provides]` accepts sixteen kinds. For most of them nothing reads the
/// declaration: `NativeExtension` grew `providers()` in plan 19 task A1 and had
/// only `tools()` before that, so a manifest could promise a provider, a view
/// or a command that no code path could ever ask for.
///
/// The obvious fix — check every declared contribution — reports eight
/// first-party bundles as broken today, because `views`, `agents`, `graders`,
/// `memory` and `session` are wired directly by `orrery-harness` rather than
/// handed over through the seam. They work. Calling them broken would be a
/// different lie in the other direction.
///
/// So a kind joins this list when **both** halves are true: the trait has a
/// method for it, and every first-party bundle supplies it through that method.
/// `Provider` joined at plan 19 task B3: `anthropic`, `openai-compat` (four
/// ids from one crate) and `fixture` all hand their [`ProviderDef`]s over
/// through `NativeExtension::providers()`, so a manifest promising a provider
/// is now held to it — which is what caught `openai-compat` registering
/// `gemini` under a manifest that declared only itself.
///
/// [`ProviderDef`]: orrery_ext_api::def::ProviderDef
pub const CHECKED: &[ContributionKind] =
    &[ContributionKind::Tool, ContributionKind::Provider];

/// What a manifest promised and the code did not hand over.
///
/// One function over `manifest.contributions()` rather than a loop per
/// collection, so a kind added to [`CHECKED`] is covered without anyone
/// remembering to write its check — the failure this replaces was precisely a
/// kind nobody remembered.
///
/// `supplied` is what the bundle actually returned, by kind. Kinds outside
/// [`CHECKED`] are ignored entirely: not reported missing, and not claimed.
#[must_use]
pub fn promised_but_absent(
    manifest: &ExtensionManifest,
    supplied: &HashMap<ContributionKind, BTreeSet<String>>,
) -> Vec<String> {
    let mut problems = Vec::new();
    for contribution in manifest.contributions() {
        if !CHECKED.contains(&contribution.kind) {
            continue;
        }
        let held = supplied
            .get(&contribution.kind)
            .is_some_and(|names| names.contains(&contribution.name));
        if !held {
            problems.push(format!(
                "the manifest promises {} `{}`, and the extension does not \
                 contribute it",
                kind_word(contribution.kind),
                contribution.name
            ));
        }
    }
    problems
}

/// What a contribution is called in a sentence a person reads.
fn kind_word(kind: ContributionKind) -> &'static str {
    match kind {
        ContributionKind::Tool => "tool",
        ContributionKind::Provider => "provider",
        ContributionKind::Renderer => "renderer",
        ContributionKind::Command => "command",
        ContributionKind::Skill => "skill",
        ContributionKind::Memory => "memory store",
        ContributionKind::Grader => "grader",
        ContributionKind::Router => "router",
        ContributionKind::SessionStore => "session store",
        ContributionKind::Mode => "mode",
        ContributionKind::View => "view",
        ContributionKind::Agent => "agent",
        ContributionKind::Workflow => "workflow",
        // `ContributionKind` is `#[non_exhaustive]`, and a kind this build has
        // no word for is still a kind: say so rather than refuse to compile.
        _ => "contribution",
    }
}

#[cfg(test)]
mod tests {
    use super::{budget_of, ceiling_of};

    #[test]
    fn the_two_ceilings_are_the_same_three_numbers() {
        let registry_side = orrery_tools::ToolBudget::new(10, 20).with_memory(30);
        let round_tripped = budget_of(ceiling_of(registry_side));
        assert_eq!(round_tripped, registry_side);
    }
}
