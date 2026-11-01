//! Interceptors from processes, as the kernel's remote stage (decision 0081).
//!
//! The kernel awaits one [`RemoteStage`] after its sync chain at five points
//! and bounds the whole of it by `limits.phaseMs.<point>`. [`ExtStage`] is that
//! stage over what extensions registered in the [`ExtRegistry`]:
//!
//! 1. **Rules first, in process** (`tool.before` only): `refuse` denies, and a
//!    `default` fills an input field the model left out. No call.
//! 2. **Rewrites chain** in layer order, closest first, each seeing what the
//!    previous one returned. A deny stops the chain.
//! 3. **Gates run in parallel** on what the chain left. Any deny wins; the
//!    first by layer order gives the reason.
//!
//! Each interceptor answers within `limits.interceptorMs.<point>`. One that
//! does not, crashes or answers what does not parse fails **closed** when it
//! could deny (a gate; a rewrite at `tool.before`) — a denial naming it — and
//! **open** otherwise: skipped, and the log names it. At most
//! `limits.interceptorsPerPhase` are asked at one point. Every deny, rewrite
//! and handled answer is audited.
//!
//! Built only when some extension registered an interceptor or a rule, so a
//! session with none pays nothing.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use orrery_audit::{Audit, AuditEvent, ContentRef};
use orrery_ext_api::context as wire;
use orrery_ext_api::hooks::Interceptor;
use orrery_ext_api::intercept::{
    InterceptMode, InterceptRule, PHASES, RequestOptions as WireOptions, ToolCallPayload,
    ToolSettled as WireSettled,
};
use orrery_ext_api::offer::ExtRegistry;
use orrery_ext_api::wire::{CallAt, VerdictWire};
use orrery_kernel::{
    ContextEdit, ContextPass, ContextView, RemoteStage, RequestOptions, StageAt, StageBudgets,
    StagePoint, ToolInput, ToolSettled,
};
use orrery_proto::{BranchId, Layer, Outcome, SessionId, TurnId, Verdict};
use orrery_session::RecalledEntry;
use serde_json::Value;

/// The session and branch calls are made on: the conversation in use.
pub(crate) type Conversation = Arc<parking_lot::RwLock<(SessionId, BranchId)>>;

/// Where a call from the host runs, for `at`.
pub(crate) fn call_at(conversation: &Conversation, agent: &str, turn: Option<TurnId>) -> CallAt {
    let (session, root) = *conversation.read();
    // A sub-agent's call, made from its own run's task, names its own branch.
    let branch = match orrery_kernel::current_branch() {
        Some(own)
            if agent != orrery_agents::MAIN
                && orrery_kernel::current_agent().as_deref() == Some(agent) =>
        {
            own
        }
        _ => root,
    };
    let at = CallAt::new(session, branch, agent);
    match turn {
        Some(turn) => at.in_turn(turn),
        None => at,
    }
}

/// The deadlines and caps `[limits]` sets (decision 0077).
#[derive(Clone, Debug)]
pub struct StageLimits {
    /// One interceptor's answer, by point.
    pub interceptor_ms: std::collections::BTreeMap<String, u64>,
    /// A whole point, by point.
    pub phase_ms: std::collections::BTreeMap<String, u64>,
    /// How many interceptors one point asks.
    pub per_phase: usize,
}

impl StageLimits {
    /// The limits as configuration resolved them.
    #[must_use]
    pub fn of(limits: &orrery_config::Limits) -> Self {
        Self {
            interceptor_ms: limits.interceptor_ms.clone(),
            phase_ms: limits.phase_ms.clone(),
            per_phase: usize::try_from(limits.interceptors_per_phase).unwrap_or(usize::MAX),
        }
    }

    /// One interceptor's deadline at `point`.
    #[must_use]
    pub fn single(&self, point: &str) -> Duration {
        Duration::from_millis(self.interceptor_ms.get(point).copied().unwrap_or(1_000))
    }

    /// The kernel's budget for each whole point.
    #[must_use]
    pub fn budgets(&self) -> StageBudgets {
        let at = |p: StagePoint| {
            Duration::from_millis(
                self.phase_ms
                    .get(p.name())
                    .copied()
                    .unwrap_or_else(|| 3 * self.single(p.name()).as_millis() as u64),
            )
        };
        StageBudgets {
            tool_before: at(StagePoint::ToolBefore),
            tool_after: at(StagePoint::ToolAfter),
            context_build: at(StagePoint::ContextBuild),
            memory_recall: at(StagePoint::MemoryRecall),
            provider_before: at(StagePoint::ProviderBefore),
        }
    }
}

impl Default for StageLimits {
    fn default() -> Self {
        Self::of(&orrery_config::Limits::default())
    }
}

/// Which layer an extension was loaded at, for ordering a chain.
pub type LayerOf = Arc<dyn Fn(&str) -> Option<Layer> + Send + Sync>;

/// The remote stage over the registry's interceptors and rules.
pub struct ExtStage {
    offers: Arc<ExtRegistry>,
    conversation: Conversation,
    limits: StageLimits,
    layer_of: LayerOf,
    audit: Audit,
}

impl std::fmt::Debug for ExtStage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ExtStage")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

/// What one interceptor said, read.
enum Said {
    Continue,
    Rewrite(Value),
    Deny(String),
    Handled(Outcome),
}

impl ExtStage {
    /// A stage over `offers`.
    #[must_use]
    pub fn new(
        offers: Arc<ExtRegistry>,
        conversation: Conversation,
        limits: StageLimits,
        layer_of: LayerOf,
        audit: Audit,
    ) -> Self {
        Self {
            offers,
            conversation,
            limits,
            layer_of,
            audit,
        }
    }

    /// Whether anything at all is registered: interceptors at any point, or
    /// rules. Nothing is, and the kernel is given no stage.
    #[must_use]
    pub fn any(offers: &ExtRegistry) -> bool {
        !offers.intercept_rules().is_empty()
            || PHASES.iter().any(|p| !offers.interceptors_at(p).is_empty())
    }

    /// The interceptors at `point` that this call reaches, closest layer
    /// first, capped.
    fn matching(&self, point: &str, at: &StageAt) -> Vec<Interceptor> {
        let mut all: Vec<Interceptor> = self
            .offers
            .interceptors_at(point)
            .into_iter()
            .filter(|i| {
                let tools = &i.filter.tools;
                let agents = &i.filter.agents;
                (tools.is_empty()
                    || at
                        .tool
                        .as_deref()
                        .is_some_and(|t| tools.iter().any(|g| glob(g, t))))
                    && (agents.is_empty() || agents.iter().any(|g| glob(g, &at.agent)))
            })
            .collect();
        // Stable: registration order within a layer.
        all.sort_by_key(|i| std::cmp::Reverse((self.layer_of)(&i.ext)));
        if all.len() > self.limits.per_phase {
            tracing::warn!(
                target: "orrery.harness.intercept",
                point,
                registered = all.len(),
                asked = self.limits.per_phase,
                "more interceptors than `limits.interceptorsPerPhase` allows; the furthest were not asked"
            );
            all.truncate(self.limits.per_phase);
        }
        all
    }

    /// Ask one interceptor under its deadline.
    async fn ask(
        &self,
        i: &Interceptor,
        point: &str,
        at: &StageAt,
        payload: Value,
    ) -> Option<Said> {
        let call = call_at(&self.conversation, &at.agent, Some(at.turn));
        let deadline = self.limits.single(point);
        match tokio::time::timeout(deadline, i.handler.run(&call, payload)).await {
            Ok(VerdictWire::Continue) => Some(Said::Continue),
            Ok(VerdictWire::Rewrite { payload }) => Some(Said::Rewrite(payload)),
            Ok(VerdictWire::Deny { reason }) => Some(Said::Deny(reason)),
            Ok(VerdictWire::Handled { result }) => Some(Said::Handled(result)),
            Ok(_) => Some(Said::Continue),
            Err(_) => {
                tracing::warn!(
                    target: "orrery.harness.intercept",
                    ext = %i.ext,
                    name = %i.name,
                    point,
                    deadline_ms = deadline.as_millis() as u64,
                    "an interceptor did not answer in time (`limits.interceptorMs.{point}`)"
                );
                None
            }
        }
    }

    fn audit(&self, i: &Interceptor, point: &str, what: &str, detail: &str) {
        tracing::info!(target: "orrery.harness.intercept", ext = %i.ext, name = %i.name, point, what, detail);
        self.audit.append(AuditEvent::Content {
            action: format!("intercept.{what}"),
            content: ContentRef::new(format!("{}.{}", i.ext, i.name), point.to_owned(), detail),
        });
    }

    /// The chain then the gates at one point. `parse` checks a rewrite; a
    /// closed point turns no answer or a bad one into a denial.
    async fn run(
        &self,
        point: &str,
        at: &StageAt,
        mut payload: Value,
        can_deny: bool,
        parse: impl Fn(&Value) -> bool,
    ) -> Verdict<Value> {
        let all = self.matching(point, at);
        if all.is_empty() {
            return Verdict::Continue;
        }
        let refused = |i: &Interceptor, why: &str| Verdict::Deny {
            reason: format!("`{}` ({}) {why}, so the call was refused", i.ext, i.name),
        };
        let mut changed = false;
        for i in all.iter().filter(|i| i.mode == InterceptMode::Rewrite) {
            match self.ask(i, point, at, payload.clone()).await {
                Some(Said::Continue) => {}
                Some(Said::Rewrite(next)) if parse(&next) => {
                    self.audit(i, point, "rewrite", &next.to_string());
                    payload = next;
                    changed = true;
                }
                Some(Said::Deny(reason)) if can_deny => {
                    self.audit(i, point, "deny", &reason);
                    return Verdict::Deny {
                        reason: format!("{reason} (`{}`)", i.ext),
                    };
                }
                Some(Said::Handled(result)) if can_deny => {
                    self.audit(i, point, "handled", &format!("{result:?}"));
                    return Verdict::Handled { result };
                }
                // Closed for a rewrite that could deny; open for one that cannot.
                Some(Said::Rewrite(_)) if can_deny => {
                    return refused(i, "answered a rewrite that does not parse");
                }
                None if can_deny => return refused(i, "did not answer in time"),
                Some(_) | None => tracing::warn!(
                    target: "orrery.harness.intercept",
                    ext = %i.ext,
                    name = %i.name,
                    point,
                    "an interceptor's answer was skipped: it did not answer, or answered what this point cannot take"
                ),
            }
        }
        let gates: Vec<&Interceptor> = all
            .iter()
            .filter(|i| i.mode == InterceptMode::Gate)
            .collect();
        if !gates.is_empty() {
            let answers = futures_util::future::join_all(
                gates
                    .iter()
                    .map(|i| self.ask(i, point, at, payload.clone())),
            )
            .await;
            for (i, said) in gates.iter().zip(answers) {
                match said {
                    Some(Said::Deny(reason)) => {
                        self.audit(i, point, "deny", &reason);
                        return Verdict::Deny {
                            reason: format!("{reason} (`{}`)", i.ext),
                        };
                    }
                    // A gate fails closed.
                    None => return refused(i, "did not answer in time"),
                    Some(_) => {}
                }
            }
        }
        if changed {
            Verdict::Rewrite(payload)
        } else {
            Verdict::Continue
        }
    }

    /// The in-process rules at `tool.before`: a refusal, or the input with
    /// its defaults filled.
    fn rules(&self, tool: &str, mut input: Value) -> Result<Option<Value>, String> {
        let mut changed = false;
        for (ext, rule) in self.offers.intercept_rules() {
            match rule {
                InterceptRule::Refuse { tools, reason } if tools.iter().any(|g| glob(g, tool)) => {
                    self.audit.append(AuditEvent::Content {
                        action: "intercept.deny".to_owned(),
                        content: ContentRef::new(ext.clone(), "tool.before".to_owned(), &reason),
                    });
                    return Err(format!("{reason} (`{ext}`)"));
                }
                InterceptRule::Default {
                    tool: t,
                    pointer,
                    value,
                } if glob(&t, tool) => {
                    changed |=
                        input.pointer(&pointer).is_none() && fill(&mut input, &pointer, value);
                }
                _ => {}
            }
        }
        Ok(changed.then_some(input))
    }
}

/// Set `pointer` in `input` when its parent exists and is an object.
fn fill(input: &mut Value, pointer: &str, value: Value) -> bool {
    let Some((parent, key)) = pointer.rsplit_once('/') else {
        return false;
    };
    match input.pointer_mut(parent).and_then(Value::as_object_mut) {
        Some(map) => {
            map.insert(key.replace("~1", "/").replace("~0", "~"), value);
            true
        }
        None => false,
    }
}

/// A `*` glob, matched whole.
pub(crate) fn glob(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !text.starts_with(first) || text.len() < first.len() + last.len() || !text.ends_with(last) {
        return false;
    }
    let mut rest = &text[first.len()..text.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(i) => rest = &rest[i + mid.len()..],
            None => return false,
        }
    }
    true
}

fn to_wire_view(view: &ContextView) -> wire::ContextView {
    let mut out = wire::ContextView::new(
        view.entries
            .iter()
            .map(|e| {
                wire::EntryRef::new(
                    e.id.to_string(),
                    e.kind.clone(),
                    e.tokens,
                    e.preview.clone(),
                )
            })
            .collect(),
        view.budget,
    );
    out.since = view.since.map(|t| t.to_string());
    out
}

/// The kernel's view as the wire carries it.
pub(crate) fn wire_view(view: &ContextView) -> wire::ContextView {
    to_wire_view(view)
}

/// Edits from the wire, by entry id; one naming no turn is dropped.
pub(crate) fn kernel_edits(edits: Vec<wire::ContextEdit>) -> Vec<ContextEdit> {
    let ids = |v: Vec<String>| {
        v.iter()
            .filter_map(|s| s.parse().ok())
            .collect::<Vec<TurnId>>()
    };
    edits
        .into_iter()
        .filter_map(|e| match e {
            wire::ContextEdit::Omit { entries } => Some(ContextEdit::Omit {
                entries: ids(entries),
            }),
            wire::ContextEdit::Replace { entries, text } => Some(ContextEdit::Replace {
                entries: ids(entries),
                text,
            }),
            wire::ContextEdit::Insert { after, text } => after
                .parse()
                .ok()
                .map(|after| ContextEdit::Insert { after, text }),
            _ => None,
        })
        .collect()
}

fn wire_edits(edits: &[ContextEdit]) -> Vec<wire::ContextEdit> {
    let ids = |v: &[TurnId]| v.iter().map(ToString::to_string).collect::<Vec<_>>();
    edits
        .iter()
        .filter_map(|e| match e {
            ContextEdit::Omit { entries } => Some(wire::ContextEdit::Omit {
                entries: ids(entries),
            }),
            ContextEdit::Replace { entries, text } => Some(wire::ContextEdit::Replace {
                entries: ids(entries),
                text: text.clone(),
            }),
            ContextEdit::Insert { after, text } => Some(wire::ContextEdit::Insert {
                after: after.to_string(),
                text: text.clone(),
            }),
            _ => None,
        })
        .collect()
}

#[async_trait]
impl RemoteStage for ExtStage {
    fn covers(&self, point: StagePoint) -> bool {
        !self.offers.interceptors_at(point.name()).is_empty()
            || (point == StagePoint::ToolBefore && !self.offers.intercept_rules().is_empty())
    }

    /// Closed where an interceptor may deny: `tool.before`.
    fn fail_closed(&self, point: StagePoint) -> bool {
        point == StagePoint::ToolBefore
    }

    async fn tool_before(&self, at: &StageAt, input: ToolInput) -> Verdict<ToolInput> {
        let tool = input.r#ref.to_string();
        let (args, mut changed) = match self.rules(&tool, input.input.clone()) {
            Err(reason) => return Verdict::Deny { reason },
            Ok(Some(filled)) => (filled, true),
            Ok(None) => (input.input.clone(), false),
        };
        let payload =
            serde_json::to_value(ToolCallPayload::new(tool, args.clone())).unwrap_or_default();
        let parse = |v: &Value| serde_json::from_value::<ToolCallPayload>(v.clone()).is_ok();
        let args = match self
            .run(StagePoint::ToolBefore.name(), at, payload, true, parse)
            .await
        {
            Verdict::Rewrite(next) => {
                changed = true;
                serde_json::from_value::<ToolCallPayload>(next).map_or(args, |p| p.input)
            }
            Verdict::Continue => args,
            Verdict::Deny { reason } => return Verdict::Deny { reason },
            Verdict::Handled { result } => return Verdict::Handled { result },
            _ => args,
        };
        if changed {
            Verdict::Rewrite(ToolInput {
                input: args,
                ..input
            })
        } else {
            Verdict::Continue
        }
    }

    async fn tool_after(&self, at: &StageAt, settled: ToolSettled) -> Verdict<Outcome> {
        let payload = serde_json::to_value(WireSettled::new(
            settled.tool.to_string(),
            settled.input,
            settled.outcome,
        ))
        .unwrap_or_default();
        let parse = |v: &Value| serde_json::from_value::<WireSettled>(v.clone()).is_ok();
        match self
            .run(StagePoint::ToolAfter.name(), at, payload, false, parse)
            .await
        {
            Verdict::Rewrite(next) => serde_json::from_value::<WireSettled>(next)
                .map_or(Verdict::Continue, |s| Verdict::Rewrite(s.outcome)),
            _ => Verdict::Continue,
        }
    }

    async fn context_build(&self, at: &StageAt, pass: ContextPass) -> Verdict<Vec<ContextEdit>> {
        let payload = serde_json::to_value(wire::ContextPass::new(
            to_wire_view(&pass.view),
            wire_edits(&pass.edits),
        ))
        .unwrap_or_default();
        let parse = |v: &Value| serde_json::from_value::<wire::ContextPass>(v.clone()).is_ok();
        match self
            .run(StagePoint::ContextBuild.name(), at, payload, false, parse)
            .await
        {
            Verdict::Rewrite(next) => serde_json::from_value::<wire::ContextPass>(next)
                .map_or(Verdict::Continue, |p| {
                    Verdict::Rewrite(kernel_edits(p.edits))
                }),
            _ => Verdict::Continue,
        }
    }

    async fn memory_recall(
        &self,
        at: &StageAt,
        _provider: &str,
        entries: Vec<RecalledEntry>,
    ) -> Verdict<Vec<RecalledEntry>> {
        let payload = serde_json::to_value(&entries).unwrap_or_default();
        let parse = |v: &Value| serde_json::from_value::<Vec<RecalledEntry>>(v.clone()).is_ok();
        match self
            .run(StagePoint::MemoryRecall.name(), at, payload, false, parse)
            .await
        {
            Verdict::Rewrite(next) => {
                serde_json::from_value(next).map_or(Verdict::Continue, Verdict::Rewrite)
            }
            _ => Verdict::Continue,
        }
    }

    async fn provider_before(
        &self,
        at: &StageAt,
        options: RequestOptions,
    ) -> Verdict<RequestOptions> {
        let mut out = WireOptions::default();
        out.max_output_tokens = Some(options.max_output_tokens);
        out.cache = options.cache_breakpoint.map(|b| Value::from(b as u64));
        out.omit_attachments = options
            .omit_attachments
            .iter()
            .map(ToString::to_string)
            .collect();
        out.effort = options.effort.clone();
        let payload = serde_json::to_value(out).unwrap_or_default();
        let parse = |v: &Value| serde_json::from_value::<WireOptions>(v.clone()).is_ok();
        match self
            .run(StagePoint::ProviderBefore.name(), at, payload, false, parse)
            .await
        {
            Verdict::Rewrite(next) => {
                let Ok(next) = serde_json::from_value::<WireOptions>(next) else {
                    return Verdict::Continue;
                };
                let mut options = options;
                options.effort = next.effort.or(options.effort);
                options.max_output_tokens =
                    next.max_output_tokens.unwrap_or(options.max_output_tokens);
                options.cache_breakpoint = next
                    .cache
                    .as_ref()
                    .and_then(Value::as_u64)
                    .map(|b| b as usize);
                options.omit_attachments = next
                    .omit_attachments
                    .iter()
                    .filter_map(|s| s.parse().ok())
                    .collect();
                Verdict::Rewrite(options)
            }
            _ => Verdict::Continue,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fill, glob};

    #[test]
    fn globs_match_whole() {
        assert!(glob("builtin.*", "builtin.bash"));
        assert!(glob("*", "x"));
        assert!(glob("mcp.*.read", "mcp.git.read"));
        assert!(!glob("builtin.*", "mcp.bash"));
        assert!(!glob("builtin.bash", "builtin.bash2"));
    }

    #[test]
    fn a_default_fills_only_a_missing_field() {
        let mut input = serde_json::json!({ "command": "ls" });
        assert!(fill(&mut input, "/timeout", serde_json::json!(30)));
        assert_eq!(input["timeout"], 30);
    }
}
