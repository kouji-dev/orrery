//! The trait every runtime implements, and the one conversion the boundary
//! needs.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::manifest::covers;
use orrery_ext_api::{CallCtx, ExtensionManifest, HostError, RuntimeKind, ToolDef};
use orrery_proto::{ContributionKind, ExtId, Grant, LoadOutcome, Outcome};
use serde_json::Value;
use tokio::sync::broadcast;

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

    /// What this host's supervisor says about an extension's process
    /// (decision 0066 §2). `None`: this host has no supervisor, and the
    /// instance state is the whole story.
    fn health(&self, ext: &ExtId) -> Option<Health> {
        let _ = ext;
        None
    }

    /// Every extension this host has loaded, as `extensions/status` shows it
    /// (decision 0066 §9). Empty: this host reports nothing.
    fn status(&self) -> Vec<ExtStatus> {
        Vec::new()
    }

    /// The workflow engine `ext` serves, when it serves one (plan 39 P8).
    /// `None`: this host reaches engines another way, or `ext` has none.
    fn workflow_engine(
        &self,
        ext: &ExtId,
    ) -> Option<Arc<dyn orrery_ext_api::workflow::WorkflowEngine>> {
        let _ = ext;
        None
    }

    /// The graders `ext` serves (plan 39 P8). Empty: none, or this host
    /// reaches graders another way.
    fn graders(&self, ext: &ExtId) -> Vec<orrery_ext_api::def::GraderDef> {
        let _ = ext;
        Vec::new()
    }

    /// The providers `ext` serves (plan 39 P7). Empty: none, or this host
    /// reaches providers another way.
    fn providers(&self, ext: &ExtId) -> Vec<orrery_ext_api::def::ProviderDef> {
        let _ = ext;
        Vec::new()
    }

    /// What happens to an extension's process that the host must act on: a
    /// crash, an unload (decision 0089 §2). `None`: this host sends none. A
    /// subscriber gets the events sent after it subscribed, and a slow one
    /// gets `RecvError::Lagged` rather than blocking the host.
    fn life_events(&self) -> Option<broadcast::Receiver<LifeEvent>> {
        None
    }
}

/// A change to an extension's process that the host acts on (decision 0089
/// §2): a placed surface of a crashed extension is marked `stopped`, and one
/// of an unloaded extension is removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LifeEvent {
    /// Its process ended without being asked to, or it could not start. Sent
    /// once per crash, and again for each later one.
    Crashed {
        /// Which extension.
        ext: ExtId,
        /// Why, for a person: the exit, and the stderr tail.
        why: String,
    },
    /// It is up again after a crash: what it placed is live again.
    Restarted {
        /// Which extension.
        ext: ExtId,
    },
    /// It was taken down by [`ExtensionHost::unload`]; it will not come back
    /// on its own.
    Unloaded {
        /// Which extension.
        ext: ExtId,
    },
}

/// Whether an extension is resident (decision 0089 §1): `[extensions.<id>]
/// resident` in config when it sets one, else the manifest's `resident`.
#[must_use]
pub fn resident_of(ext: &str, manifest: bool, overrides: &BTreeMap<String, bool>) -> bool {
    overrides.get(ext).copied().unwrap_or(manifest)
}

/// One extension's row in `extensions/status` (decision 0066 §9). The field
/// names are the wire's: `orrery ext list` reads them as they are.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ExtStatus {
    /// Which extension.
    pub id: ExtId,
    /// Its runtime, as its manifest writes it.
    pub runtime: String,
    /// `running`, `parked`, `stopped`, `crashed`, `broken`, `linked` (in the
    /// kernel's process), `skipped`, `failed`.
    pub state: String,
    /// The process it runs in, while it runs.
    pub pid: Option<u32>,
    /// Private memory of that process, bytes.
    pub memory_bytes: Option<u64>,
    /// CPU of that process since it was last asked, percent of one core.
    pub cpu_percent: Option<f32>,
    /// How long that process has been up, seconds.
    pub uptime_secs: Option<u64>,
    /// How many times it was started again after a crash.
    pub restarts: Option<u32>,
}

impl ExtStatus {
    /// A row with only the id, the runtime and the state known.
    #[must_use]
    pub fn new(id: ExtId, runtime: impl Into<String>, state: impl Into<String>) -> Self {
        Self {
            id,
            runtime: runtime.into(),
            state: state.into(),
            pid: None,
            memory_bytes: None,
            cpu_percent: None,
            uptime_secs: None,
            restarts: None,
        }
    }
}

/// An extension's process as its supervisor sees it.
///
/// Apart from [`InstanceState`](orrery_ext_api::InstanceState) on purpose: a
/// load that came up `Degraded` stays so, while a crash is a moment the next
/// call recovers from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Health {
    /// Running, parked or not started yet: the next call reaches it.
    Healthy,
    /// It crashed. The next call restarts it, after a backoff.
    Crashed {
        /// How it ended: exit code and its last stderr.
        why: String,
    },
    /// It crashed too often. Calls fail at once until the window passes or it
    /// is restarted.
    Broken {
        /// What to do about it, naming `orrery ext show <id>`.
        why: String,
    },
}

impl Health {
    /// Whether its tools can be offered as working.
    #[must_use]
    pub const fn is_healthy(&self) -> bool {
        matches!(self, Health::Healthy)
    }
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
        // Where nothing cuts a result (MCP, a workflow), all a tool may emit
        // is read: `None` is left to mean an older host.
        result_bytes: Some(budget.result_bytes.unwrap_or(budget.output_bytes)),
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
        result_bytes: ceiling.result_bytes,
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
pub const CHECKED: &[ContributionKind] = &[ContributionKind::Tool, ContributionKind::Provider];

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
    use std::collections::BTreeMap;

    use super::{budget_of, ceiling_of, resident_of};

    #[test]
    fn the_two_ceilings_are_the_same_four_numbers() {
        let registry_side = orrery_tools::ToolBudget::new(10, 20)
            .with_memory(30)
            .with_result(15);
        let round_tripped = budget_of(ceiling_of(registry_side));
        assert_eq!(round_tripped, registry_side);
    }

    #[test]
    fn a_call_nothing_cuts_still_says_how_much_is_read() {
        let ceiling = ceiling_of(orrery_tools::ToolBudget::new(10, 20));
        assert_eq!(ceiling.result_bytes, Some(20));
    }

    /// Decision 0089 §1: the manifest's `resident` holds unless config says otherwise.
    #[test]
    fn config_overrides_the_manifest_either_way() {
        let none = BTreeMap::new();
        assert!(
            !resident_of("ci-watch", false, &none),
            "no override: the manifest's false"
        );
        assert!(
            resident_of("ci-watch", true, &none),
            "no override: the manifest's true"
        );

        let off: BTreeMap<String, bool> = [("ci-watch".to_owned(), false)].into();
        assert!(
            !resident_of("ci-watch", true, &off),
            "config false beats manifest true"
        );
        let on: BTreeMap<String, bool> = [("ci-watch".to_owned(), true)].into();
        assert!(
            resident_of("ci-watch", false, &on),
            "config true beats manifest false"
        );
        assert!(
            !resident_of("other", false, &on),
            "an override names one extension"
        );
    }
}
