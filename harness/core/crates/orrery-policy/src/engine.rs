//! Layers, subjects, and the one sync `fn` that decides.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use arc_swap::ArcSwap;
use orrery_audit::{Audit, AuditEvent, Digest};
use orrery_platform::{Os, Shell};
use orrery_proto::{
    AgentScope, Aspect, CallId, Capability, ConsentAnswerKind, ConsentPrompt, ExtId, Layer,
    Placement, PromptId, RuleId, Subject,
};

use crate::call::PendingCall;
use crate::error::{PolicyError, Warning};
use crate::explain::{Explanation, RuleMatch};
use crate::home::{self, Homes};
use crate::r#match::Compiled;
use crate::parse::{self, LoadedLayer};
use crate::rule::{Rule, RuleList};
use crate::token::{CapabilityToken, ResolvedScope, TokenLedger, TokenMinter};

/// What was decided. **Denial is a value**, not an error.
#[non_exhaustive]
#[derive(Debug)]
pub enum Decision {
    /// Allowed. The token is single-use and good for this call only.
    Allow {
        /// The permission itself.
        token: CapabilityToken,
        /// What allowed it.
        rule: RuleId,
    },
    /// The user has to be asked.
    Ask {
        /// What to show them. Boxed: a prompt can carry a whole surface, and a
        /// `Decision` is returned from every single check.
        prompt: Box<ConsentPrompt>,
        /// What requires the ask.
        rule: RuleId,
        /// What happens if nobody answers, or if consent is turned off.
        fallback: Box<Decision>,
        /// The call this is about, so an answer mints a token tied to it and
        /// revoked with it. A prompt is a thing shown to a person and carries
        /// no call id of its own.
        call: CallId,
        /// What the answer would permit.
        aspect: Aspect,
        /// The resolved target the answer would permit it over.
        scope: ResolvedScope,
    },
    /// Refused.
    Deny {
        /// What refused it.
        rule: RuleId,
        /// Why, in words a person can act on.
        reason: String,
    },
}

/// The three verdicts, ordered, with `Deny` lowest.
///
/// This is the ordering narrowing runs under: a handler may only move a
/// decision **down** it.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Verdict {
    /// Refused.
    Deny,
    /// The user has to be asked.
    Ask,
    /// Allowed.
    Allow,
}

impl From<RuleList> for Verdict {
    fn from(list: RuleList) -> Self {
        match list {
            RuleList::Deny => Verdict::Deny,
            RuleList::Ask => Verdict::Ask,
            RuleList::Allow => Verdict::Allow,
        }
    }
}

impl Decision {
    /// Where this sits on the ordering.
    #[must_use]
    pub fn verdict(&self) -> Verdict {
        match self {
            Decision::Allow { .. } => Verdict::Allow,
            Decision::Ask { .. } => Verdict::Ask,
            Decision::Deny { .. } => Verdict::Deny,
        }
    }

    /// The rule that produced it.
    #[must_use]
    pub fn rule(&self) -> RuleId {
        match self {
            Decision::Allow { rule, .. }
            | Decision::Ask { rule, .. }
            | Decision::Deny { rule, .. } => *rule,
        }
    }

    /// The narrower of two decisions, with ties going to the first.
    ///
    /// This is the whole of narrowing enforcement: a handler returns a
    /// `Decision` and the engine keeps `min(proposed, returned)`.
    #[must_use]
    pub fn min(self, other: Decision) -> Decision {
        if other.verdict() < self.verdict() {
            other
        } else {
            self
        }
    }

    /// A refusal with no rule behind it.
    #[must_use]
    pub fn denied(reason: impl Into<String>) -> Decision {
        Decision::Deny {
            rule: no_rule(),
            reason: reason.into(),
        }
    }
}

/// The id a decision carries when no rule produced it — the closed default, a
/// handler's refusal, a panic.
#[must_use]
pub fn no_rule() -> RuleId {
    RuleId::from_uuid(uuid::Uuid::nil())
}

/// How a session answers `ask`.
///
/// `ask` is the **verdict**; consent is the **interaction**. A rule in the `ask`
/// list produces [`Decision::Ask`], which the kernel turns into a
/// `consent.request` frame; the answer comes back as `consent.answer`. A profile
/// with [`ConsentMode::Never`] resolves every ask to its fallback without
/// prompting anybody.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum ConsentMode {
    /// Ask the person, and remember `allow always` / `deny always` for the
    /// session. The CLI's `--consent once`.
    #[default]
    Ask,
    /// Never ask: every ask is allowed. The CLI's `--consent always`, for a
    /// run whose operator has already decided.
    Always,
    /// Never ask: every ask takes its fallback, a denial, so CI cannot hang.
    Never,
}

impl ConsentMode {
    fn byte(self) -> u8 {
        match self {
            Self::Ask => 0,
            Self::Always => 1,
            Self::Never => 2,
        }
    }

    fn of_byte(byte: u8) -> Self {
        match byte {
            1 => Self::Always,
            2 => Self::Never,
            _ => Self::Ask,
        }
    }

    /// The mode a word names: `always`, `once` or `never`.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "always" => Some(Self::Always),
            "once" => Some(Self::Ask),
            "never" => Some(Self::Never),
            _ => None,
        }
    }
}

/// How long a prompt waits for an answer before its fallback applies.
pub const CONSENT_DEADLINE_MS: u64 = 60_000;

/// What became of one question put to a person.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// They answered.
    Answered(ConsentAnswerKind),
    /// The deadline passed.
    TimedOut,
    /// Nobody attached can answer; the reason names why.
    Nobody(String),
}

/// Whoever puts a consent prompt in front of a person and waits.
///
/// Implemented by the composition root, which owns the wire. It must resolve
/// by the deadline it is given: a prompt that can wait forever is a run that
/// hangs.
#[async_trait::async_trait]
pub trait Prompter: Send + Sync + std::fmt::Debug {
    /// Ask, and wait for the answer, the deadline or the discovery that
    /// nobody can answer.
    async fn ask(&self, prompt: &ConsentPrompt, deadline_ms: u64) -> Asked;
}

/// An answer to a [`ConsentPrompt`], or the absence of one.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ConsentAnswer {
    /// They answered.
    Answered(ConsentAnswerKind),
    /// Nobody answered before the deadline.
    TimedOut,
}

/// Every layer's rules, compiled against one workspace root.
#[derive(Debug)]
pub struct ResolvedRules {
    root: PathBuf,
    homes: Homes,
    /// Compiled, in evaluation order: every deny, then every ask, then every
    /// allow, then the built-in ask before a command. Within a list, layers run **closest first** and rules in the order
    /// they were written, so first match wins with specificity irrelevant.
    rules: Vec<Compiled>,
    warnings: Vec<Warning>,
}

impl ResolvedRules {
    /// An empty rule set, which denies everything.
    #[must_use]
    pub fn empty(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            homes: Homes::current(),
            rules: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// The workspace root paths resolve against.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// What load raised.
    #[must_use]
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// The rule behind an id.
    #[must_use]
    pub fn rule(&self, id: RuleId) -> Option<&Rule> {
        self.rules.iter().find(|c| c.rule.id == id).map(|c| &c.rule)
    }

    /// Whether somebody wrote which commands the agent may start: an `allow`
    /// or an `ask` about `spawn` that is not the built-in one.
    fn names_commands(&self) -> bool {
        self.rules.iter().any(|c| {
            c.rule.aspect == Aspect::Spawn
                && c.rule.subject == Subject::Agent
                && c.rule.list != RuleList::Deny
                && !floor_spawn_ask(&c.rule)
        })
    }

    /// Whether an `allow = ["spawn(*)"]` of `subject` covers every line.
    fn allows_every_command(&self, subject: &Subject) -> bool {
        self.rules.iter().any(|c| {
            c.rule.aspect == Aspect::Spawn
                && c.rule.subject == *subject
                && c.rule.list == RuleList::Allow
                && c.any_command()
        })
    }

    /// How many rules there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Whether there are none, in which case everything is denied.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// The first rule that matches this call for this subject, and its verdict.
    ///
    /// Lists in order — deny, ask, allow — and **first match wins**: an allow
    /// can never carve an exception out of a deny, because the deny list has
    /// already been walked.
    ///
    /// `path` is the call's normalised path, shared by every subject one decision asks about.
    fn first_match(
        &self,
        call: &PendingCall,
        subject: &Subject,
        path: &crate::r#match::Names,
    ) -> Option<&Compiled> {
        self.rules
            .iter()
            .find(|c| c.rule.subject == *subject && c.matches_in(call, path))
    }

    /// Whether the call is about a file in Orrery's own folder, which no rule opens.
    #[must_use]
    pub fn in_closed_home(&self, call: &PendingCall) -> bool {
        self.closed_home(call, &crate::r#match::Names::default())
    }

    fn closed_home(&self, call: &PendingCall, path: &crate::r#match::Names) -> bool {
        crate::r#match::is_path_aspect(call.aspect)
            && self
                .homes
                .closed(call.aspect, path.real(&call.target, &self.root))
    }

    /// Whether this subject has any rules written about it at all.
    ///
    /// A subject with **no rule file of its own inherits its parent's set**; a
    /// subject with one narrows it. "A rule file narrows a sub-agent, it never
    /// widens one" is about what a file does, not about the absence of one —
    /// and a sub-agent nobody wrote rules for should be able to do what the
    /// agent that spawned it can do, not nothing.
    #[must_use]
    pub fn mentions(&self, subject: &Subject) -> bool {
        self.rules.iter().any(|c| c.rule.subject == *subject)
    }

    /// Every rule that was looked at for this subject, matched or not.
    fn considered(&self, call: &PendingCall, subject: &Subject) -> Vec<RuleMatch> {
        let path = crate::r#match::Names::default();
        self.rules
            .iter()
            .filter(|c| c.rule.subject == *subject && c.rule.aspect == call.aspect)
            .map(|c| RuleMatch::of(&c.rule, c.matches_in(call, &path)))
            .collect()
    }
}

/// Builds a [`ResolvedRules`] from config layers.
///
/// Layers may be added in any order; the builder sorts them so that **deny runs
/// before ask before allow**, the built-in ask before a command after them all,
/// and within a list the closest layer first. That is
/// what makes deny a union across layers and a managed deny final: the managed
/// deny has already been walked before any allow is looked at, from any layer.
#[derive(Debug)]
pub struct PolicyBuilder {
    root: PathBuf,
    homes: Homes,
    loaded: Vec<LoadedLayer>,
    forbid_regex: bool,
}

impl PolicyBuilder {
    /// A builder rooted at a workspace.
    ///
    /// The root is canonicalised once, so every path pattern and every call
    /// target resolve against the same real directory.
    #[must_use]
    pub fn new(root: impl AsRef<Path>) -> Self {
        let root =
            dunce::canonicalize(root.as_ref()).unwrap_or_else(|_| root.as_ref().to_path_buf());
        Self {
            root,
            homes: Homes::current(),
            loaded: Vec::new(),
            forbid_regex: false,
        }
    }

    /// Use these as Orrery's own folders, instead of `ORRERY_HOME` and the one in the person's home.
    #[must_use]
    pub fn homes(mut self, folders: impl IntoIterator<Item = PathBuf>) -> Self {
        self.homes = Homes::of(folders);
        self
    }

    /// Forbid the `re:` escape hatch outright.
    ///
    /// Open question 2 of the plan, decided: **yes, a managed layer can forbid
    /// it.** It is the same shape as `ext`-style load-time policy, it costs one
    /// flag, and an organisation that has decided nobody writes unreadable
    /// permission rules should not have to review every layer to enforce it.
    #[must_use]
    pub fn forbid_regex(mut self) -> Self {
        self.forbid_regex = true;
        self
    }

    /// Add one config file's rules.
    ///
    /// # Errors
    ///
    /// When the file does not parse, or uses `re:` while it is off.
    pub fn layer_toml(
        mut self,
        text: &str,
        file: impl AsRef<Path>,
        layer: Layer,
        regex_allowed: bool,
    ) -> Result<Self, PolicyError> {
        let allowed = regex_allowed && !self.forbid_regex;
        let loaded = parse::load_toml(text, file, layer, allowed)?;
        self.loaded.push(loaded);
        Ok(self)
    }

    /// Add rules built in code.
    #[must_use]
    pub fn layer_rules(mut self, layer: Layer, rules: Vec<Rule>) -> Self {
        self.loaded.push(LoadedLayer {
            layer,
            rules,
            warnings: Vec::new(),
        });
        self
    }

    /// Compile everything.
    ///
    /// # Errors
    ///
    /// When a pattern does not compile.
    pub fn build(self) -> Result<ResolvedRules, PolicyError> {
        let mut warnings = Vec::new();
        let mut flat: Vec<Rule> = Vec::new();
        for loaded in self.loaded {
            warnings.extend(loaded.warnings);
            flat.extend(loaded.rules);
        }
        if self.forbid_regex {
            if let Some(bad) = flat.iter().find(|r| r.selector.regex.is_some()) {
                return Err(PolicyError::RegexForbidden {
                    rule: bad.text.clone(),
                });
            }
        }

        // Deny before ask before allow; within a list, closest layer first, and
        // within a layer, the order the rules were written. The built-in ask
        // before a command comes last of all: a person's allow answers it
        // (decision 0202 §1).
        let mut indexed: Vec<(usize, Rule)> = flat.into_iter().enumerate().collect();
        indexed.sort_by(|(ai, a), (bi, b)| {
            floor_spawn_ask(a)
                .cmp(&floor_spawn_ask(b))
                .then_with(|| a.list.cmp(&b.list))
                .then_with(|| b.layer.cmp(&a.layer))
                .then_with(|| ai.cmp(bi))
        });

        let mut rules = Vec::with_capacity(indexed.len());
        for (_, rule) in indexed {
            rules.push(Compiled::new(rule, &self.root)?);
        }
        Ok(ResolvedRules {
            root: self.root,
            homes: self.homes,
            rules,
            warnings,
        })
    }
}

/// Rules, the matcher, the minter and the audit, behind one sync `check`.
///
/// # Rules decide whether to ask; the broker and the token decide what can be
/// touched
///
/// Claude Code's docs are candid that a `Bash(curl *)` deny stops
/// `curl https://x` but not `/usr/bin/curl https://x` or `sh -c 'curl
/// https://x'`. Patterns describe intent; they do not enforce. A `spawn` grant
/// is enforced where the process is created, by `orrery-broker`, against a
/// token — not by the string that matched.
#[derive(Debug)]
pub struct PolicyEngine {
    rules: ArcSwap<ResolvedRules>,
    minter: TokenMinter,
    audit: Audit,
    /// The [`ConsentMode`], as a byte: a session may switch it while it runs.
    consent: std::sync::atomic::AtomicU8,
    /// Who puts an `ask` to a person. Set by the composition root once it has
    /// a wire; without one an ask is refused.
    prompter: std::sync::RwLock<Option<Arc<dyn Prompter>>>,
    /// `allow always` / `deny always` for this session: per rule, and for a
    /// command per line (decision 0202 §5).
    remembered: std::sync::Mutex<std::collections::HashMap<(RuleId, Kept), ConsentAnswerKind>>,
    /// The extensions whose manifest declares `spawn` and whose load granted it
    /// (decision 0132 §8): what [`PolicyEngine::check_own_spawn`] lets past the floor's ask.
    starts_own: std::sync::RwLock<std::collections::HashSet<ExtId>>,
    /// The folders of [`PolicyEngine::set_own_output`], as paths are compared.
    own_output: ArcSwap<Vec<String>>,
}

/// What an "always" is about, beside its rule.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Kept {
    /// Everything the rule asks before.
    Rule,
    /// One command line, in one folder or in all. Its digest: a line can be long, and can hold a secret.
    Line(Digest, Option<PathBuf>),
}

/// What the built-in floor's rules name as their file (`orrery_config` re-exports it).
pub const FLOOR_SOURCE: &str = "<built-in default>";

/// Whether `rule` is the floor's `ask = ["spawn(*)"]` (decision 0132 §1).
fn floor_spawn_ask(rule: &Rule) -> bool {
    rule.aspect == Aspect::Spawn
        && rule.list == RuleList::Ask
        && rule.source.file.as_path() == Path::new(FLOOR_SOURCE)
}

impl PolicyEngine {
    /// An engine over a rule set.
    ///
    /// Takes a [`ResolvedRules`] or an `Arc` of one, so a composition root that
    /// resolved the rules once — and hands the *same* set to `permissions
    /// explain` and to the kernel — does not have to compile them twice.
    #[must_use]
    pub fn new(rules: impl Into<Arc<ResolvedRules>>) -> Self {
        Self {
            rules: ArcSwap::new(rules.into()),
            minter: TokenMinter::new(Arc::new(TokenLedger::new())),
            audit: orrery_audit::null(),
            consent: std::sync::atomic::AtomicU8::new(ConsentMode::default().byte()),
            prompter: std::sync::RwLock::new(None),
            remembered: std::sync::Mutex::new(std::collections::HashMap::new()),
            starts_own: std::sync::RwLock::new(std::collections::HashSet::new()),
            own_output: ArcSwap::default(),
        }
    }

    /// Where this session's own printed output is kept, as `(state folder, folder inside it)`.
    ///
    /// The agent is told to read it there, so a read no rule decides is allowed, wherever the
    /// state folder is (decision 0206). A `deny` or an `ask` that matches still decides, and
    /// writing is never covered. Only the state folder's own links are followed: a link put in
    /// the place of a session's folder opens nothing.
    pub fn set_own_output(&self, folders: impl IntoIterator<Item = (PathBuf, PathBuf)>) {
        let here = std::env::current_dir().unwrap_or_default();
        self.own_output.store(Arc::new(
            folders
                .into_iter()
                .map(|(state, inside)| {
                    let state = crate::r#match::real_path(&state.to_string_lossy(), &here);
                    crate::r#match::key(&state.join(inside))
                })
                .collect(),
        ));
    }

    /// Record whether `ext` declared `spawn` and was granted it at load.
    pub fn set_starts_own(&self, ext: &ExtId, granted: bool) {
        let mut set = self.starts_own.write().expect("starts_own");
        if granted {
            set.insert(ext.clone());
        } else {
            set.remove(ext);
        }
    }

    /// Whether `ext` declared `spawn` and was granted it at load.
    #[must_use]
    pub fn starts_own(&self, ext: &ExtId) -> bool {
        self.starts_own.read().expect("starts_own").contains(ext)
    }

    /// [`PolicyEngine::check`] for a command extension `ext` starts for itself,
    /// outside any tool call (decision 0132 §8). Checked as `subject`, or as
    /// `ext:<id>` once a rule written for it names `spawn`, so its own rules
    /// narrow too. When `ext` declared `spawn` and was granted it at load, the
    /// floor's `ask` alone allows it; any rule a person wrote still decides.
    #[must_use]
    pub fn check_own_spawn(
        &self,
        call: &PendingCall,
        ext: &ExtId,
        subject: &Subject,
        scope: &AgentScope,
    ) -> Decision {
        let own = Subject::Ext(ext.clone());
        // A rule for `ext:<id>` about something else must not refuse its commands.
        let names_spawn = self
            .rules
            .load()
            .rules
            .iter()
            .any(|c| c.rule.subject == own && c.rule.aspect == Aspect::Spawn);
        let subject = if names_spawn { &own } else { subject };
        self.decide(call, subject, Some(scope), self.starts_own(ext))
    }

    /// Record every decision in an audit stream.
    #[must_use]
    pub fn with_audit(mut self, audit: Audit) -> Self {
        self.audit = audit;
        self
    }

    /// Use a minter — and therefore a ledger — the broker already holds.
    #[must_use]
    pub fn with_minter(mut self, minter: TokenMinter) -> Self {
        self.minter = minter;
        self
    }

    /// Set what an `ask` verdict does.
    #[must_use]
    pub fn with_consent(mut self, consent: ConsentMode) -> Self {
        self.consent = std::sync::atomic::AtomicU8::new(consent.byte());
        self
    }

    /// Who asks the person when a rule says `ask`.
    ///
    /// Interior, because the engine is shared before the wire exists: the
    /// composition root sets this once it has one. `None` refuses every ask.
    pub fn set_prompter(&self, prompter: Option<Arc<dyn Prompter>>) {
        *self.prompter.write().expect("prompter") = prompter;
    }

    /// The mode in force.
    #[must_use]
    pub fn consent_mode(&self) -> ConsentMode {
        ConsentMode::of_byte(self.consent.load(std::sync::atomic::Ordering::SeqCst))
    }

    /// Switch the mode while the session runs: an editor's mode picker
    /// (plan 51). The next `ask` follows it; a prompt already open is not
    /// answered by it.
    pub fn set_consent(&self, consent: ConsentMode) {
        self.consent
            .store(consent.byte(), std::sync::atomic::Ordering::SeqCst);
    }

    /// The ledger the broker redeems against.
    #[must_use]
    pub fn ledger(&self) -> &Arc<TokenLedger> {
        self.minter.ledger()
    }

    /// The rules in force right now.
    #[must_use]
    pub fn rules(&self) -> arc_swap::Guard<Arc<ResolvedRules>> {
        self.rules.load()
    }

    /// Swap the rule set without blocking a single in-flight `check`.
    pub fn reload(&self, rules: ResolvedRules) {
        self.rules.store(Arc::new(rules));
    }

    /// **Sync. Pure. No I/O is possible from here.**
    ///
    /// Not "fast enough": being a non-async `fn` makes "policy performs no I/O"
    /// a compile-time property rather than a convention.
    ///
    /// A subject's effective set is its own rules **intersected with its
    /// parent's**: a rule file narrows a sub-agent, it never widens one. With no
    /// rule matching at all the answer is [`Decision::Deny`], because a
    /// permission system whose default is "yes" is a permission system in name. The one file it
    /// may read without a rule is what its own session printed ([`Self::set_own_output`]).
    #[must_use]
    pub fn check(&self, call: &PendingCall, subject: &Subject, scope: &AgentScope) -> Decision {
        self.decide(call, subject, Some(scope), false)
    }

    /// Whether `subject` may put a surface on `placement` (`ui(<placement>)`,
    /// decision 0088 §2).
    ///
    /// Asked like any call, so `deny` and `ask` rules, consent and the audit
    /// all apply. The difference is the default: with no rule that names the
    /// placement, the answer is **allow** (see [`outcome`]). The decision's
    /// [`Decision::verdict`] and [`Decision::rule`] say what decided it; the
    /// rule is [`no_rule`] when nothing did.
    #[must_use]
    pub fn check_placement(&self, placement: Placement, subject: &Subject) -> Decision {
        self.decide(
            &PendingCall::new(Aspect::Ui, placement.as_str()),
            subject,
            None,
            false,
        )
    }

    /// The decision behind [`check`](Self::check),
    /// [`check_placement`](Self::check_placement) and
    /// [`check_own_spawn`](Self::check_own_spawn).
    fn decide(
        &self,
        call: &PendingCall,
        subject: &Subject,
        scope: Option<&AgentScope>,
        own_spawn: bool,
    ) -> Decision {
        let rules = self.rules.load();
        let own = self.own_output.load();
        let mut out = outcome(&rules, &own, call, subject, scope);
        // The floor asks before the agent's commands, not before an extension's own, until somebody lists commands.
        if own_spawn && out.rule.is_some_and(floor_spawn_ask) && !rules.names_commands() {
            out.verdict = Verdict::Allow;
        }
        let decision = self.dress(&rules, call, &out);
        let decision = self.in_mode(decision, out.uncovered, call, &rules);
        self.record(call, subject, &decision, &rules);
        decision
    }

    /// What the consent mode makes of an ask; anything else as it is.
    ///
    /// `always` answers what a rule asks. It does not add a command to a list
    /// somebody wrote: what the list leaves out is refused (decision 0202 §4).
    fn in_mode(
        &self,
        decision: Decision,
        uncovered: bool,
        call: &PendingCall,
        rules: &ResolvedRules,
    ) -> Decision {
        let Decision::Ask { .. } = &decision else {
            return decision;
        };
        match self.consent_mode() {
            ConsentMode::Never => self.consent(decision, ConsentAnswer::TimedOut),
            ConsentMode::Always if uncovered && rules.names_commands() => Decision::Deny {
                rule: decision.rule(),
                reason: format!(
                    "{}your rules name the commands the agent may start, and they do not cover this one: {}",
                    call.place(),
                    allow_hint(call)
                ),
            },
            ConsentMode::Always => self.consent(
                decision,
                ConsentAnswer::Answered(ConsentAnswerKind::AllowOnce),
            ),
            ConsentMode::Ask => decision,
        }
    }

    /// [`PolicyEngine::check`] for a call already granted outside the rules:
    /// what a shipped extension's manifest declares, or the endpoint a provider
    /// setup configures (plan 39 P7; provisional, pending decision 0066 open
    /// question 1). Only the closed default turns into an allow: a rule that
    /// matches — `deny`, `ask` or `allow` — still decides, so a deny always
    /// wins. The agent's scope ceiling is not asked: the grant is the host's
    /// for an extension, not the agent's (the main agent's ceiling carries no
    /// `net` at all). A file is never granted this way.
    #[must_use]
    pub fn check_granted(
        &self,
        call: &PendingCall,
        subject: &Subject,
        scope: &AgentScope,
    ) -> Decision {
        let _ = scope;
        self.unless_a_rule(call, subject, false)
    }

    /// [`PolicyEngine::check`] for a command the person typed on their own
    /// command line (decision 0201 §2): a `deny` or an `ask` that matches it
    /// decides. The floor's `ask`, the closed default and the agent's scope are
    /// about what an agent wants, so they do not.
    #[must_use]
    pub fn check_typed(&self, call: &PendingCall, subject: &Subject) -> Decision {
        self.unless_a_rule(call, subject, true)
    }

    /// Allowed unless a rule that matches says otherwise; `typed`: the floor's
    /// `ask` for commands is not such a rule, and the audit names the person.
    fn unless_a_rule(&self, call: &PendingCall, subject: &Subject, typed: bool) -> Decision {
        let rules = self.rules.load();
        let mut out = outcome(&rules, &self.own_output.load(), call, subject, None);
        if typed {
            // The lists are about what an agent may start.
            out.uncovered = false;
            out.rule = out.rule.filter(|rule| !floor_spawn_ask(rule));
        }
        let decision = match out.rule {
            None if !crate::r#match::is_path_aspect(call.aspect) => Decision::Allow {
                token: self.minter.mint(
                    call.call,
                    call.aspect,
                    resolved_scope(call, &rules),
                    no_rule(),
                ),
                rule: no_rule(),
            },
            _ => self.dress(&rules, call, &out),
        };
        let decision = self.in_mode(decision, out.uncovered, call, &rules);
        let who = if typed { &Subject::Person } else { subject };
        self.record(call, who, &decision, &rules);
        decision
    }

    /// [`PolicyEngine::check`], and when the verdict is `ask`, wait for the
    /// person: the prompter puts the question, the answer or the deadline's
    /// fallback settles it, and the answer is audited.
    ///
    /// `check` stays pure; the only thing awaited here is the prompter, which
    /// is bounded by its deadline.
    pub async fn check_settled(
        &self,
        call: &PendingCall,
        subject: &Subject,
        scope: &AgentScope,
    ) -> Decision {
        self.check_settled_as(call, subject, scope, None).await
    }

    /// [`PolicyEngine::check_settled`], the prompt naming `asked_by`.
    pub async fn check_settled_as(
        &self,
        call: &PendingCall,
        subject: &Subject,
        scope: &AgentScope,
        asked_by: Option<Subject>,
    ) -> Decision {
        let decision = self.check(call, subject, scope);
        self.settle_as(decision, asked_by).await
    }

    /// Settle a [`Decision::Ask`] with the person; anything else is returned
    /// as it is.
    pub async fn settle(&self, decision: Decision) -> Decision {
        self.settle_as(decision, None).await
    }

    /// [`PolicyEngine::settle`], with the prompt naming `asked_by` as who
    /// wants this, when that is not who the check ran as: a tool a sub-agent
    /// called asks for its effect under the caller's rules, but the person
    /// should read `sub-1 wants to write …` (plan 37 task 6).
    pub async fn settle_as(&self, decision: Decision, asked_by: Option<Subject>) -> Decision {
        let Decision::Ask {
            rule,
            prompt,
            aspect,
            scope,
            ..
        } = &decision
        else {
            return decision;
        };
        // For a command an allow is that line in that folder: what was on screen. A refusal holds in every folder, for the
        // line, or for all of a rule somebody wrote.
        let (allowed, denied) = if *aspect == Aspect::Spawn {
            let floor = self.rules.load().rule(*rule).is_some_and(floor_spawn_ask);
            let digest = Digest::of_bytes(scope.target.as_bytes());
            let line = |folder| Kept::Line(digest.clone(), folder);
            (
                line(scope.root.clone()),
                if floor { line(None) } else { Kept::Rule },
            )
        } else {
            (Kept::Rule, Kept::Rule)
        };
        let (rule, mut prompt) = (*rule, (**prompt).clone());
        if let Some(who) = asked_by {
            // A sub-agent's ask reads as its own: `sub-1 wants — …`.
            if let Subject::SubAgent(name) = &who {
                prompt.reason = format!("{name} wants — {}", prompt.reason);
            }
            prompt.subject = who;
        }
        let remembered = {
            let kept = self.remembered.lock().expect("remembered");
            let of = |kept_as: &Kept, kind| {
                kept.get(&(rule, kept_as.clone()))
                    .copied()
                    .filter(|k| *k == kind)
            };
            of(&denied, ConsentAnswerKind::DenyAlways)
                .or_else(|| of(&allowed, ConsentAnswerKind::AllowAlways))
        };
        match remembered {
            Some(ConsentAnswerKind::DenyAlways) => {
                self.audit_answer(&prompt, "deny-always");
                return Decision::Deny {
                    rule,
                    reason: format!(
                        "denied: you answered deny always for this {} earlier this session",
                        if denied == Kept::Rule {
                            "rule"
                        } else {
                            "command"
                        }
                    ),
                };
            }
            Some(kind) => {
                self.audit_answer(&prompt, "allow-always");
                return self.consent(decision, ConsentAnswer::Answered(kind));
            }
            None => {}
        }
        let prompter = self.prompter.read().expect("prompter").clone();
        let Some(prompter) = prompter else {
            self.audit_answer(&prompt, "timeout");
            return match decision {
                Decision::Ask { fallback, .. } => *fallback,
                other => other,
            };
        };
        match prompter.ask(&prompt, CONSENT_DEADLINE_MS).await {
            Asked::Answered(kind) => {
                let about = match kind {
                    ConsentAnswerKind::AllowAlways => Some(allowed),
                    ConsentAnswerKind::DenyAlways => Some(denied),
                    _ => None,
                };
                if let Some(about) = about {
                    self.remembered
                        .lock()
                        .expect("remembered")
                        .insert((rule, about), kind);
                }
                self.audit_answer(&prompt, answer_word(kind));
                self.consent(decision, ConsentAnswer::Answered(kind))
            }
            Asked::TimedOut => {
                self.audit_answer(&prompt, "timeout");
                Decision::Deny {
                    rule,
                    reason: format!(
                        "denied: no answer in {} s; the person is away: do not try this again until they ask",
                        CONSENT_DEADLINE_MS / 1000
                    ),
                }
            }
            Asked::Nobody(why) => {
                self.audit_answer(&prompt, "timeout");
                Decision::Deny { rule, reason: why }
            }
        }
    }

    /// Put `prompt` to the person, for a question no rule decides (decision
    /// 0112). `--consent always` allows it once; `never`, nobody to ask, or no
    /// answer in time is `None`. The caller keeps the answer.
    pub async fn ask_person(&self, prompt: &ConsentPrompt) -> Option<ConsentAnswerKind> {
        match self.consent_mode() {
            ConsentMode::Always => {
                self.audit_answer(prompt, "allow-once");
                return Some(ConsentAnswerKind::AllowOnce);
            }
            ConsentMode::Never => return None,
            _ => {}
        }
        let prompter = self.prompter.read().expect("prompter").clone()?;
        match prompter.ask(prompt, CONSENT_DEADLINE_MS).await {
            Asked::Answered(kind) => {
                self.audit_answer(prompt, answer_word(kind));
                Some(kind)
            }
            Asked::TimedOut => {
                self.audit_answer(prompt, "timeout");
                None
            }
            Asked::Nobody(_) => None,
        }
    }

    fn audit_answer(&self, prompt: &ConsentPrompt, answer: &str) {
        self.audit.append(AuditEvent::ConsentAnswer {
            prompt: prompt.id,
            answer: answer.to_owned(),
        });
    }

    /// Fold an answer into an [`Decision::Ask`]. Consumes the decision.
    #[must_use]
    pub fn consent(&self, decision: Decision, answer: ConsentAnswer) -> Decision {
        let Decision::Ask {
            rule,
            fallback,
            call,
            aspect,
            scope,
            ..
        } = decision
        else {
            return decision;
        };
        match answer {
            ConsentAnswer::TimedOut => *fallback,
            ConsentAnswer::Answered(
                ConsentAnswerKind::AllowOnce | ConsentAnswerKind::AllowAlways,
            ) => Decision::Allow {
                token: self.minter.mint(call, aspect, scope, rule),
                rule,
            },
            ConsentAnswer::Answered(_) => Decision::Deny {
                rule,
                reason: "refused by the person".to_owned(),
            },
        }
    }

    /// Dry-run a call: what would happen, which rule would do it, and where
    /// that rule is written.
    ///
    /// The verdict is [`PolicyEngine::check`]'s verdict, because both come from
    /// the same [`outcome`]: naming the rule, the layer, the file and the line
    /// is the *only* thing this adds. It has to be the only thing. When the two
    /// worked the answer out separately they disagreed about a subject nobody
    /// had written a rule about, and the tool list — which is built from this
    /// side — came out empty for a run that would have been allowed.
    #[must_use]
    pub fn explain(&self, call: &PendingCall, subject: &Subject) -> Explanation {
        self.explained(call, subject, None)
    }

    /// The same dry run, against a scope's grant as well as the rules.
    ///
    /// [`PolicyEngine::explain`] answers as a scope that narrows nothing would;
    /// this answers for one particular sub-agent, ceiling included.
    #[must_use]
    pub fn explain_in(
        &self,
        call: &PendingCall,
        subject: &Subject,
        scope: &AgentScope,
    ) -> Explanation {
        self.explained(call, subject, Some(scope))
    }

    fn explained(
        &self,
        call: &PendingCall,
        subject: &Subject,
        scope: Option<&AgentScope>,
    ) -> Explanation {
        let rules = self.rules.load();
        let own = self.own_output.load();
        let outcome = outcome(&rules, &own, call, subject, scope);
        let inherited = outcome.subject != *subject;
        // Decision 0132 §8: the floor's ask, for an extension's start it marks as its own.
        let floor_for_ext = match subject {
            Subject::Ext(ext) if outcome.rule.is_some_and(floor_spawn_ask) => Some(ext),
            _ => None,
        };
        let listed = rules.names_commands();
        let own_spawn = !listed && floor_for_ext.is_some_and(|ext| self.starts_own(ext));
        let reason = match (outcome.rule, &outcome.refusal) {
            (Some(rule), None) if floor_for_ext.is_some() && !listed => format!(
                "`{}` in the ask list of the built-in default asks before every command; a start `{subject}` marks as its own machinery is {} without asking, because its orrery.toml {} `[requires] spawn` granted at load",
                rule.text,
                if own_spawn { "allowed" } else { "not allowed" },
                if own_spawn { "has" } else { "does not have" },
            ),
            (_, Some(why)) => why.clone(),
            (Some(rule), None) if inherited => format!(
                "`{}` in the {} list, inherited from `{}`",
                rule.text,
                rule.list.keyword(),
                outcome.subject
            ),
            (Some(rule), None) => {
                format!("`{}` in the {} list", rule.text, rule.list.keyword())
            }
            (None, None) if outcome.verdict == Verdict::Allow && call.aspect == Aspect::Read => {
                "it is what this session's own commands printed, and no rule decides about it"
                    .to_owned()
            }
            (None, None) if outcome.verdict == Verdict::Allow => {
                "no rule names this placement, and a placement is allowed by default".to_owned()
            }
            (None, None) => "no rule matched, and the default is to refuse".to_owned(),
        };
        Explanation {
            subject: subject.clone(),
            request: call.match_text(),
            verdict: if own_spawn {
                Verdict::Allow
            } else {
                outcome.verdict
            },
            rule: outcome.rule.map(|rule| RuleMatch::of(rule, true)),
            considered: subjects_for(&rules, subject)
                .iter()
                .flat_map(|s| rules.considered(call, s))
                .collect(),
            reason,
        }
    }

    /// Turn an [`Outcome`] into a decision: mint the token, build the prompt.
    ///
    /// Nothing here chooses anything — the choosing happened in [`outcome`].
    fn dress(&self, rules: &ResolvedRules, call: &PendingCall, outcome: &Outcome<'_>) -> Decision {
        let Some(matched) = outcome.rule else {
            if outcome.verdict == Verdict::Allow {
                // A placement, or the session's own output: allowed with no rule behind it.
                return Decision::Allow {
                    token: self.minter.mint(
                        call.call,
                        call.aspect,
                        resolved_scope(call, rules),
                        no_rule(),
                    ),
                    rule: no_rule(),
                };
            }
            return Decision::denied(
                outcome
                    .refusal
                    .clone()
                    .unwrap_or_else(|| "no rule matched, and the default is to refuse".to_owned()),
            );
        };
        let rule = matched.id;
        match outcome.verdict {
            Verdict::Deny => Decision::Deny {
                rule,
                reason: format!("`{}` denies `{}`", matched.text, call.match_text()),
            },
            Verdict::Allow => Decision::Allow {
                token: self
                    .minter
                    .mint(call.call, call.aspect, resolved_scope(call, rules), rule),
                rule,
            },
            Verdict::Ask => Decision::Ask {
                prompt: Box::new(ConsentPrompt {
                    id: PromptId::new(),
                    subject: outcome.subject.clone(),
                    capabilities: vec![Capability::scoped(call.aspect, [call.target.clone()])],
                    // The folder first: a narrow bar cuts the end.
                    reason: format!(
                        "{}`{}` asks before `{}`",
                        call.place(),
                        matched.text,
                        call.match_text()
                    ),
                    rule: Some(rule),
                    surface: None,
                }),
                rule,
                fallback: Box::new(Decision::Deny {
                    rule,
                    reason: unanswered(
                        call,
                        outcome.uncovered && rules.names_commands(),
                        matched.source.file.as_path() != Path::new(FLOOR_SOURCE),
                    ),
                }),
                call: call.call,
                aspect: call.aspect,
                scope: resolved_scope(call, rules),
            },
        }
    }

    fn record(
        &self,
        call: &PendingCall,
        subject: &Subject,
        decision: &Decision,
        rules: &ResolvedRules,
    ) {
        let rule = rules.rule(decision.rule());
        self.audit.append(AuditEvent::CapabilityDecision {
            subject: subject.clone(),
            request: call.audit_text(),
            verdict: match decision.verdict() {
                Verdict::Allow => orrery_audit::Verdict::Allow,
                Verdict::Ask => orrery_audit::Verdict::Ask,
                Verdict::Deny => orrery_audit::Verdict::Deny,
            },
            rule: rule.map(|r| r.id),
            rule_text: rule.map(|r| r.text.clone()),
            layer: rule.map(|r| r.layer),
            reason: match decision {
                Decision::Deny { reason, .. } => Some(reason.clone()),
                _ => None,
            },
        });
    }
}

/// What the rules say about one call, before anybody dresses it up.
///
/// **The one thing both `check` and `explain` are built from.** A decision
/// mints a token from it and an explanation prints the rule behind it; neither
/// works the answer out for itself, so neither can drift from the other.
#[derive(Debug)]
struct Outcome<'r> {
    /// Whose rules answered — not always the subject that asked, because a
    /// subject nobody wrote about inherits.
    subject: Subject,
    /// The rule that answered, when a rule did.
    rule: Option<&'r Rule>,
    /// What the answer is.
    verdict: Verdict,
    /// Why, when no rule allowed it: the closed default, or the scope's own
    /// ceiling. `None` whenever `rule` is `Some`.
    refusal: Option<String>,
    /// For a command: the built-in ask, or an ask about one part of a chained
    /// line, is what stood for some subject of the chain. No list covers it, so
    /// `--consent always` does not add it to one (decision 0202 §4).
    uncovered: bool,
}

/// Whose rules a call is judged against, in the order they are consulted.
///
/// A subject's effective set is its own rules **intersected with its parent's**:
/// a rule file narrows a sub-agent, it never widens one. A subject with no rule
/// written about it at all inherits its parent's set outright, rather than
/// being silently denied everything.
fn subjects_for(rules: &ResolvedRules, subject: &Subject) -> Vec<Subject> {
    match (parent_of(subject), rules.mentions(subject)) {
        (Some(parent), false) => vec![parent],
        (Some(parent), true) => vec![subject.clone(), parent],
        (None, _) => vec![subject.clone()],
    }
}

/// Why an ask nobody answered was refused, and the rule that allows it next
/// time. A command's line can hold a secret, so a `spawn` names its program only.
/// `listed`: the person's rules name commands and not this one, so
/// `--consent always` would not allow it either. `written`: the ask is one
/// somebody wrote, and it is read before any allow.
fn unanswered(call: &PendingCall, listed: bool, written: bool) -> String {
    format!(
        "{}nobody answered, and an unanswered ask refuses: {}{}{}",
        call.place(),
        allow_hint(call),
        if written {
            "; an `ask` rule of yours is read before it, so change that one too"
        } else {
            ""
        },
        if listed {
            ""
        } else {
            ", or pass `--consent always`"
        }
    )
}

/// The program `line` starts with, whole: to the closing quote of a quoted one, and past an escaped space where the
/// shell has them, so a rule made of it never covers another program. `None` when no rule can name it alone: a quote never
/// closes, or it holds a `*`.
fn program_of(line: &str) -> Option<&str> {
    let (mut quote, mut escaped) = (None, false);
    for (i, c) in line.char_indices() {
        if std::mem::take(&mut escaped) {
            continue;
        }
        match quote {
            q if c == '\\' && q != Some('\'') && <Os as Shell>::BACKSLASH_ESCAPES => escaped = true,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c.is_whitespace() => return Some(&line[..i]).filter(|p| !p.contains('*')),
            None => {}
        }
    }
    Some(line).filter(|p| quote.is_none() && !p.contains('*'))
}

/// Whether `line` sets a variable before its program (`A=1 make`, `A+=1 make`).
fn sets_a_variable(line: &str) -> bool {
    line.split_once('=').is_some_and(|(name, _)| {
        let name = name.strip_suffix('+').unwrap_or(name);
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// The rule that would allow this call, as a sentence a person can follow.
/// A `spawn` names its program; a line the matcher splits into parts can only
/// be allowed by `spawn(*)`, and the sentence says why.
fn allow_hint(call: &PendingCall) -> String {
    if call.aspect == Aspect::Spawn {
        let line = call.target.trim();
        if line.is_empty() {
            return "give it a command to run".to_owned();
        }
        // No rule: the value may be a secret, and a `*` in its place would cover other programs.
        if sets_a_variable(line) {
            return "run it without setting a variable before its program, so a rule can name the program".to_owned();
        }
    }

    let (rule, why) = match call.aspect {
        Aspect::Spawn if crate::r#match::chained(&call.target).is_some() => (
            "spawn(*)".to_owned(),
            " (the line chains, groups or redirects commands, and only `spawn(*)` allows such a line)",
        ),
        Aspect::Spawn => (
            {
                let line = call.target.trim();
                let Some(program) = program_of(line) else {
                    return "write its program without a `*` and with every quote closed, so a rule can name it".to_owned();
                };
                // `build *` covers `build` too, and more than was asked.
                let rest = if program.len() < line.len() { " *" } else { "" };
                // Without `cmd: `, the `C:` of a path is read as the name before a pattern.
                let cmd = if program.contains(':') { "cmd: " } else { "" };
                let folder = match call.outside() {
                    None => String::new(),
                    // These mean something in a rule.
                    Some(f)
                        if f.trim() != f
                            || f.contains(|c: char| {
                                c.is_control() || "*?[]{}(),`\\".contains(c)
                            }) =>
                    {
                        return "run it in the workspace, so a rule can name it".to_owned();
                    }
                    Some(f) => format!(", param:cwd={f}"),
                };
                format!("spawn({cmd}{program}{rest}{folder})")
            },
            "",
        ),
        aspect => (
            format!("{}({})", crate::parse::aspect_word(aspect), call.target),
            "",
        ),
    };
    // As TOML takes it: in `".\build"` the `\b` is a backspace.
    let rule = rule.replace('\\', "\\\\").replace('"', "\\\"");
    format!("add `[permissions] allow = [\"{rule}\"]` to your config.toml{why}")
}

/// The answer to one call: the narrowest verdict across the subject chain,
/// then the scope's own grant, which no rule can widen.
///
/// Ties go to the first subject consulted, which is the caller's own, so a
/// denial names the rule that is actually about them.
fn outcome<'r>(
    rules: &'r ResolvedRules,
    own_output: &[String],
    call: &PendingCall,
    subject: &Subject,
    scope: Option<&AgentScope>,
) -> Outcome<'r> {
    if crate::r#match::is_path_aspect(call.aspect)
        && crate::r#match::is_network_or_device(&call.target)
    {
        return Outcome {
            refusal: Some(format!(
                "`{}` is a network or device path, or a stream of a file: Orrery reads and writes files on this machine only; copy the file into the workspace first",
                call.match_text()
            )),
            subject: subject.clone(),
            rule: None,
            verdict: Verdict::Deny,
            uncovered: false,
        };
    }
    let path = crate::r#match::Names::default();
    let own = call.aspect == Aspect::Read
        && own_output
            .iter()
            .any(|folder| home::below(path.real(&call.target, &rules.root), folder).is_some());
    if !own && rules.closed_home(call, &path) {
        return Outcome {
            refusal: Some(home::refusal(&call.match_text())),
            subject: subject.clone(),
            rule: None,
            verdict: Verdict::Deny,
            uncovered: false,
        };
    }
    let mut best: Option<Outcome<'r>> = None;
    let mut uncovered = false;
    for subject in subjects_for(rules, subject) {
        let matched = rules.first_match(call, &subject, &path);
        uncovered |= matched.is_some_and(|m| {
            floor_spawn_ask(&m.rule)
                || m.rule.list == RuleList::Ask
                    && !m.any_command()
                    && path.is_chained(call)
                    && !rules.allows_every_command(&subject)
        });
        let next = match matched {
            Some(matched) => Outcome {
                subject,
                rule: Some(&matched.rule),
                verdict: Verdict::from(matched.rule.list),
                refusal: None,
                uncovered,
            },
            // A placement with no rule is allowed: placing a surface is how the
            // screen is used, and only a rule should stop it (decision 0088 §2). The session's own
            // output is allowed to the agent, not to a sub-agent somebody wrote rules for.
            None if call.aspect == Aspect::Ui || own && subject == Subject::Agent => Outcome {
                subject,
                rule: None,
                verdict: Verdict::Allow,
                refusal: None,
                uncovered,
            },
            None => Outcome {
                refusal: Some(if call.aspect == Aspect::Spawn {
                    format!(
                        "{}no rule allows `{}` for `{subject}`: {}",
                        call.place(),
                        call.match_text(),
                        allow_hint(call)
                    )
                } else {
                    format!("no rule allows `{}` for `{subject}`", call.match_text())
                }),
                subject,
                rule: None,
                verdict: Verdict::Deny,
                uncovered,
            },
        };
        best = Some(match best {
            Some(best) if best.verdict <= next.verdict => best,
            _ => next,
        });
    }
    let mut best = best.expect("a subject chain is never empty");
    best.uncovered = uncovered;

    // The scope's grant is the sub-agent's declared ceiling. A capability the
    // scope does not carry is not available to it however the rules read — and
    // only a verdict above `Deny` is left to lose, so a rule that already
    // refused keeps the credit for refusing.
    if let Some(scope) = scope {
        if best.verdict > Verdict::Deny && !scope_permits(scope, call) {
            best = Outcome {
                refusal: Some(format!(
                    "`{}` is outside the scope granted to `{}`",
                    call.match_text(),
                    scope.agent
                )),
                subject: best.subject,
                rule: None,
                verdict: Verdict::Deny,
                uncovered,
            };
        }
    }
    best
}

fn resolved_scope(call: &PendingCall, rules: &ResolvedRules) -> ResolvedScope {
    if crate::r#match::is_path_aspect(call.aspect) {
        ResolvedScope::new(crate::r#match::normalise_path(&call.target, rules.root()))
            .under(rules.root().to_path_buf())
    } else {
        let scope = ResolvedScope::new(call.target.clone());
        // Where it runs, when that is not where the session works.
        match call.outside().or(call.below.as_deref()) {
            Some(folder) => scope.under(folder),
            None => scope,
        }
    }
}

/// Whose rules also apply. An extension and a sub-agent both sit under the
/// agent, and the agent sits under nobody.
fn parent_of(subject: &Subject) -> Option<Subject> {
    match subject {
        Subject::Agent => None,
        _ => Some(Subject::Agent),
    }
}

/// Whether the scope's grant carries this aspect at all.
///
/// The grant is the sub-agent's declared ceiling from plan 01; the rules are the
/// operator's. A call has to clear both.
fn scope_permits(scope: &AgentScope, call: &PendingCall) -> bool {
    if scope.grant.capabilities.is_empty() {
        // An empty grant is the empty grant, not an unqualified one — except
        // for the main agent's default scope, which carries none and is not
        // meant to narrow anything. Treat "no capabilities declared at all" as
        // "the grant is not being used to narrow", and let the rules decide.
        return true;
    }
    scope
        .grant
        .capabilities
        .iter()
        .filter(|c| c.aspect == call.aspect)
        .any(|c| {
            // A pattern aspect is not an exact-match set: the rules narrow it,
            // not this. Only the exact-match aspects are checked by name here.
            c.scope.is_empty()
                || !call.aspect.is_exact_match()
                || c.scope.iter().any(|s| s == &call.target || s == "*")
        })
}

fn answer_word(kind: ConsentAnswerKind) -> &'static str {
    match kind {
        ConsentAnswerKind::AllowOnce => "allow-once",
        ConsentAnswerKind::AllowAlways => "allow-always",
        ConsentAnswerKind::DenyAlways => "deny-always",
        _ => "deny",
    }
}
