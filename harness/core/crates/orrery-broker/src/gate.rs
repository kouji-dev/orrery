//! The join between the registry's dispatch and the policy engine.
//!
//! Plan 04 shipped `AllowAll` as the stub for step 4 of dispatch, with a note
//! that plan 07 substitutes the real thing. This is the substitution: it lives
//! here rather than in either crate because it is the only place that knows
//! both, and because a tool call reaching the outside world goes through this
//! crate anyway.
//!
//! It also does the load-time half — [`grant_for`] — which is what makes an
//! extension denied `spawn` **degrade** instead of failing.

use std::sync::Arc;

use orrery_policy::{Decision, PendingCall, PolicyEngine};
use orrery_proto::{AgentScope, Aspect, Capability, Consent, ExtId, Grant, Subject, ToolRef};
use orrery_tools::{CallCtx, PolicyCheck, PolicyDecision};

/// The real step 4: the policy engine, behind the registry's trait.
#[derive(Debug)]
pub struct EngineGate {
    engine: Arc<PolicyEngine>,
}

impl EngineGate {
    /// Gate every dispatch on this engine.
    #[must_use]
    pub fn new(engine: Arc<PolicyEngine>) -> Self {
        Self { engine }
    }

    /// The engine behind it.
    #[must_use]
    pub fn engine(&self) -> &Arc<PolicyEngine> {
        &self.engine
    }

    fn pending(r#ref: &ToolRef, input: &serde_json::Value, ctx: &CallCtx) -> PendingCall {
        let mut call = PendingCall::tool(r#ref.to_string()).in_call(ctx.call);
        // `tool(builtin.bash: rm *)`: the specifier is the command a tool runs.
        if let Some(command) = input.get("command").and_then(|v| v.as_str()) {
            call = call.with_specifier(command);
        }
        if let Some(map) = input.as_object() {
            for (k, v) in map {
                if let Some(s) = v.as_str() {
                    call = call.with_param(k, s);
                }
            }
        }
        call
    }

    /// A command the person typed is their answer (decision 0020 §2): an
    /// `ask` rule asks the person, and they just asked for this call
    /// themselves. A `deny` still refuses them.
    fn typed_by_person(&self, call: &PendingCall, ctx: &CallCtx) -> Option<PolicyDecision> {
        (ctx.subject == Subject::Person
            && self.engine.explain(call, &ctx.subject).verdict == orrery_policy::Verdict::Ask)
            .then_some(PolicyDecision::Allow)
    }

    /// Git writes (`git.commit`, `git.push`, `git.pr`) word their own ask and
    /// refusal (platform decision 0008 §4): the ask carries the exact command
    /// and the key that always allows it, the refusal names the key and the fix.
    fn worded(decision: Decision, r#ref: &ToolRef, input: &serde_json::Value) -> Decision {
        use orrery_policy::git::{Decision as Git, GitAction, GitPolicy, Rule};
        let Some(action) = GitAction::from_tool(&r#ref.to_string()) else {
            return decision;
        };
        let command = action.command(input);
        let target = action.target(input);
        let policy_for = |rule| {
            let mut p = GitPolicy::default();
            match action {
                GitAction::Commit => p.commit = rule,
                GitAction::Push => p.push = rule,
                GitAction::Pr => p.pr = rule,
            }
            p
        };
        match decision {
            Decision::Ask {
                mut prompt,
                rule,
                fallback,
                call,
                aspect,
                scope,
            } => {
                if let Git::Ask { message } =
                    policy_for(Rule::Ask).check_command(action, &target, &command)
                {
                    prompt.reason = message;
                }
                Decision::Ask {
                    prompt,
                    rule,
                    fallback,
                    call,
                    aspect,
                    scope,
                }
            }
            Decision::Deny { rule, .. } => match policy_for(Rule::Deny).check(action, &target) {
                Git::Deny { message } => Decision::Deny {
                    rule,
                    reason: message,
                },
                _ => Decision::Deny {
                    rule,
                    reason: String::new(),
                },
            },
            other => other,
        }
    }

    fn decided(decision: Decision) -> PolicyDecision {
        match decision {
            Decision::Allow { .. } => PolicyDecision::Allow,
            // An `ask` that reaches the synchronous check has nobody to answer
            // it, which is a refusal, never an allow.
            Decision::Ask { rule, .. } => PolicyDecision::Deny {
                rule,
                reason: "this call needs consent, and none was given".to_owned(),
            },
            Decision::Deny { rule, reason } => PolicyDecision::Deny { rule, reason },
            // A verdict this crate has not been taught yet refuses, because a
            // gate that does not understand an answer has not been told yes.
            other => PolicyDecision::Deny {
                rule: other.rule(),
                reason: "the policy engine returned a verdict this gate does not know".to_owned(),
            },
        }
    }
}

#[async_trait::async_trait]
impl PolicyCheck for EngineGate {
    fn check(&self, r#ref: &ToolRef, input: &serde_json::Value, ctx: &CallCtx) -> PolicyDecision {
        let call = Self::pending(r#ref, input, ctx);
        if let Some(allowed) = self.typed_by_person(&call, ctx) {
            return allowed;
        }
        let decision = self.engine.check(&call, &ctx.subject, &ctx.scope);
        Self::decided(Self::worded(decision, r#ref, input))
    }

    async fn check_settled(
        &self,
        r#ref: &ToolRef,
        input: &serde_json::Value,
        ctx: &CallCtx,
    ) -> PolicyDecision {
        let call = Self::pending(r#ref, input, ctx);
        if let Some(allowed) = self.typed_by_person(&call, ctx) {
            return allowed;
        }
        // An `ask` waits on the person here (plan 37); every other verdict is
        // the engine's answer as it stands.
        let decision = Self::worded(
            self.engine.check(&call, &ctx.subject, &ctx.scope),
            r#ref,
            input,
        );
        Self::decided(self.engine.settle(decision).await)
    }

    fn categorically_denies(&self, subject: &Subject, r#ref: &ToolRef) -> bool {
        let call = PendingCall::tool(r#ref.to_string());
        let explained = self.engine.explain(&call, subject);
        explained.verdict == orrery_policy::Verdict::Deny
    }
}

/// The aspects an extension is offered whether or not its manifest names one.
///
/// This is what the run path handed out unconditionally: `Capability::all` for
/// each of these four, for every extension, forever — which is why "an
/// extension denied `spawn` degrades" could not happen on the run path, because
/// `spawn` was never missing. They are still the *starting* set (a manifest
/// that asks for nothing is not an extension that may do nothing), and
/// [`grant_for`] is what takes one away again.
const BASELINE: &[Aspect] = &[Aspect::Tool, Aspect::Read, Aspect::Write, Aspect::Spawn];

/// What policy actually grants one extension, aspect by aspect.
///
/// **This is the phase-3 criterion, on the run path.** The loader hands this
/// grant to the host; the host disables every tool whose `requires` names an
/// aspect the grant does not carry
/// ([`orrery_host::host::disabled_by_grant`](../../orrery_host/host/fn.disabled_by_grant.html)),
/// and a load with a disabled tool is [`LoadOutcome::Degraded`] with the tool
/// named. So an extension whose `spawn` is refused loads, keeps every tool that
/// did not need `spawn`, and is *reported* — rather than failing, and rather
/// than being offered a tool it can never run.
///
/// # What is asked, and of whom
///
/// The subject is [`Subject::Ext`], so `[permissions."ext:<id>"]` narrows one
/// extension and the agent's own rules are inherited behind it — the same
/// subject chain a dispatch goes through, so a rule cannot mean one thing at
/// load and another at call time.
///
/// Each aspect is asked about the targets the manifest declared for it
/// (`spawn = ["*"]` asks about `spawn(*)`), or about `*` when it declared
/// none. **One refused target refuses the aspect**: a grant is coarse — it
/// carries an aspect or it does not — and pretending a partly-refused
/// capability is whole is how a tool comes to be offered and then denied at the
/// moment it is used.
///
/// An [`Decision::Ask`] counts as refused here for the same reason: there is
/// nobody to answer a question at load time, and the engine the harness builds
/// runs [`ConsentMode::Never`](orrery_policy::ConsentMode) anyway. Except on
/// `spawn`, since 2026-11-12: the floor asks before every process start, and a
/// person may allow only some commands, so refusing either at load would take
/// the shell away. `spawn` is granted unless a deny covers it whole or no rule
/// allows or asks about it; each start is still checked when it is made.
/// `net` likewise (audit item 81): granted unless a deny covers it whole, each
/// request checked per host when made. Files in Orrery's own folder too: each call is refused.
#[must_use]
pub fn grant_for(
    engine: &PolicyEngine,
    ext: &ExtId,
    wants: &[Capability],
    consent: Consent,
    scope: &AgentScope,
) -> Grant {
    grant_with(engine, ext, wants, consent, scope, false)
}

/// [`grant_for`], for one of ours (decision 0069 §5): the `net` and `creds`
/// its manifest declares count as granted unless a rule says otherwise —
/// what the linked first-party providers had (decision 0068 §2). A deny
/// still wins.
#[must_use]
pub fn grant_for_shipped(
    engine: &PolicyEngine,
    ext: &ExtId,
    wants: &[Capability],
    consent: Consent,
    scope: &AgentScope,
) -> Grant {
    grant_with(engine, ext, wants, consent, scope, true)
}

/// Whether a shipped extension's declared `aspect` counts as granted.
#[must_use]
pub fn shipped_grants(aspect: Aspect) -> bool {
    matches!(aspect, Aspect::Net | Aspect::Creds)
}

fn grant_with(
    engine: &PolicyEngine,
    ext: &ExtId,
    wants: &[Capability],
    consent: Consent,
    scope: &AgentScope,
    shipped: bool,
) -> Grant {
    let subject = Subject::Ext(ext.clone());
    let mut aspects: Vec<Aspect> = BASELINE.to_vec();
    for want in wants {
        if !aspects.contains(&want.aspect) {
            aspects.push(want.aspect);
        }
    }

    let mut capabilities = Vec::new();
    for aspect in aspects {
        let targets = declared_targets(wants, aspect);
        let granted = targets.iter().all(|target| {
            let call = PendingCall::new(aspect, target.clone());
            // A session started in Orrery's own folder: its file tools load, and each call is
            // refused with the reason. Losing them here would say nothing. A deny still wins.
            let here = PendingCall::new(aspect, ".");
            if engine.rules().in_closed_home(&here) && engine.rules().in_closed_home(&call) {
                return !engine
                    .explain_in(&call, &subject, scope)
                    .considered
                    .iter()
                    .any(|r| r.matched && r.list == orrery_policy::RuleList::Deny);
            }
            let decision =
                if shipped && shipped_grants(aspect) && wants.iter().any(|w| w.aspect == aspect) {
                    engine.check_granted(&call, &subject, scope)
                } else {
                    engine.check(&call, &subject, scope)
                };
            if aspect == Aspect::Spawn {
                return spawn_can_start(engine, &call, &subject, scope);
            }
            // Each request is checked per host when made; only a whole deny refuses here.
            if aspect == Aspect::Net {
                return !denied_whole(engine, &call, &subject, scope);
            }
            matches!(decision, Decision::Allow { .. })
        });
        if granted {
            // `all`, not the manifest's narrower scope: the scope a call is
            // held to is the policy engine's, checked again at the moment of
            // the call. Narrowing here as well would be a second, coarser copy
            // of the same rules — and the day the two disagreed, the one
            // nobody could see would win.
            capabilities.push(Capability::all(aspect));
        }
    }
    // Decision 0132 §8: a declared, granted `spawn` starts the extension's own commands.
    engine.set_starts_own(
        ext,
        wants.iter().any(|w| w.aspect == Aspect::Spawn)
            && capabilities.iter().any(|c| c.aspect == Aspect::Spawn),
    );
    Grant {
        capabilities,
        consent,
    }
}

/// Whether `spawn` is granted at load: unless a deny covers the whole target,
/// some `allow` or `ask` about `spawn` is enough, because a narrowed allow
/// (`spawn(curl *)`) or an ask still lets some command start, and every start
/// is checked again, and asked, when it is made.
fn spawn_can_start(
    engine: &PolicyEngine,
    call: &PendingCall,
    subject: &Subject,
    scope: &AgentScope,
) -> bool {
    !denied_whole(engine, call, subject, scope)
        && engine
            .explain_in(call, subject, scope)
            .considered
            .iter()
            .any(|r| r.list != orrery_policy::RuleList::Deny)
}

/// Whether a `deny` rule covers the whole of `call`'s target.
fn denied_whole(
    engine: &PolicyEngine,
    call: &PendingCall,
    subject: &Subject,
    scope: &AgentScope,
) -> bool {
    let explained = engine.explain_in(call, subject, scope);
    explained.verdict == orrery_policy::Verdict::Deny
        && explained
            .rule
            .as_ref()
            .is_some_and(|r| r.list == orrery_policy::RuleList::Deny)
}

/// What the manifest asked for under one aspect, or `*` when it asked for the
/// aspect without naming anything.
fn declared_targets(wants: &[Capability], aspect: Aspect) -> Vec<String> {
    let declared: Vec<String> = wants
        .iter()
        .filter(|c| c.aspect == aspect)
        .flat_map(|c| c.scope.clone())
        .collect();
    if declared.is_empty() {
        vec!["*".to_owned()]
    } else {
        declared
    }
}
