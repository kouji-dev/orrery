# Extension API additions — a proposal

**Status.** Settled on 2026-10-25 as decisions
[0073](../decisions/0073-the-context-api-lists-every-call.md)–[0084](../decisions/0084-mcp-a-replaceable-connector.md),
which are the record. This file stays as how they were reached, with the API sketches the plan
will build from. Where the two differ, the decisions win.
**Input.** [`pi-extension-api-comparison.md`](pi-extension-api-comparison.md) — what Pi's plugins
showed is missing. Pi is the probe, not the model: nothing here copies Pi's names or shapes, and
no Pi plugin is to be ported.
**Scope.** For each gap category: the decision to take, the **new** Rust API only (existing
interfaces are not repeated), the wire and TypeScript shape, why it takes that form, what it
costs, and where it rubs against what is already decided.

## Rules every proposal here follows

Each comes from a decision or an invariant already in force.

1. **Our vocabulary.** Names extend Orrery's own: pass / turn / run, `SendTarget`,
   `ext.state` / `ext.message`, the kernel's phase names, roles, `*Handler` traits registered on
   `ExtCtx`, wire methods as `area/verb` (camelCase compounds, as `broker/fetchStream`), context
   API names as `area.verb`. None of Pi's: no `sendMessage`, `deliverAs`, `triggerTurn`,
   `appendEntry`, `exposure`, `loadout`.
2. **A core default and a named override.** Every replaceable part has one implementation in
   core that runs with no extension installed and no round trip. An extension registers a named
   implementation; a config key picks it, as `driver = "<name>"` and `router = "<name>"` do
   today; unset means the default. Installing an extension never silently replaces a part
   ([invariant 3](../vision.md); [0009](../decisions/0009-core-owns-the-boundary.md) §1;
   [0014](../decisions/0014-core-mechanisms-extensions-shapes.md) §4;
   [0003](../decisions/0003-config-is-the-setup.md)). The loop and the system prompt already
   work this way (driver, workflows, `system_prompt` and its `{{agent_tools}}`); this extends the
   pattern to context, memory, compaction, tool selection and MCP.
3. **The extension decides, core enforces and records** (0009, open question 1 as answered).
   An override narrows, never widens, what policy, roles and the visible set allow. A rewritten
   tool input is policy-checked after the rewrite. What reaches the model is recorded as resolved
   content (invariant 7). Everything is charged to a budget (invariant 6) and audited (invariant 2).
4. **Data first, else a call with a deadline**
   ([0067](../decisions/0067-policy-and-router-hooks-out-of-process.md)). A gate fails closed; a
   rewrite fails open.
5. **Nothing above the cache breakpoint changes per pass**
   ([`context.rs`](../../core/crates/orrery-kernel/src/context.rs); [plan 12](../plans/12-memory.md)).
6. **Observe on the bus, gate in the chain** (0014 §5).
7. **Continuation is data** ([0008](../decisions/0008-run-and-agents.md) §1): input to the
   inbox, or a hold. Nothing returns "continue".
8. **One API, every runtime** ([0016](../decisions/0016-one-context-api-every-runtime.md)): a
   call exists in `context-api.json`, the Rust SDK and `@getorrery/ext` together, each with its
   binding test, a `docs-site/extend` page and a conformance fixture.
9. **Additive only** (invariant 10): `orrery-ext/1` stays. New methods, optional fields and new
   variants of `#[non_exhaustive]` types; an older guest that does not know a method keeps working.
10. **Defaults cost nothing.** With no extension installed, nothing below adds a round trip to a
    pass or to a tool call.

Types not marked `// new` exist today.

## Answers so far (the user, 2026-10-25)

| Question | Answer | Where |
|---|---|---|
| C1 · default memory | **None is implemented now.** The memory contract is defined so one can be added later, and memory reaches the agent **as tools**, not as something the harness injects on its own. | §C |
| C2 · compaction | **A contract anyone can implement, reached as tools too.** The default summarises with the `summariser` role, whose prompt and model the user can override. | §C |
| B1–B3 · interceptors from a process | **Async with a timeout** — the one compromise; in-process interceptors stay sync. Phases: `tool.before`, `tool.after`, `context.build`, `memory.recall`; the compactor is a part. Several on one phase compose by rules taken from Claude Code and Pi. | §B |
| I1 · MCP connector | **Stays in process** for now. | §I |
| D · model calls | A **model** call. It defaults to the caller's model, can name another (its own config, a role, a granted `provider:model`), takes a system prompt and effort, and falls back when the model cannot be called. | §D |
| R16 · who said it | Every message carries **who produced it**: the main loop by default, `ext:<id>.model` / `ext:<id>.agent` for an extension's calls, drawn as a nested block. | §K |
| Caps | Yes: on runs an extension starts, holds, interceptors per phase, model calls, and `provider.before`. | §Caps |
| D2 · a model call's default | **The caller's model**: a sub-agent's call uses the sub-agent's model. | §D |
| M1 · memory tools | **Memory is the memory tools.** Core defines them; the memory extension chosen in config implements them. There is no separate "memory provider" idea. | §C |
| B4 · a deny inside the chain | **It stops the chain at once**, as the in-process chain does: the call will not run, so nothing after it needs to see it. | §B |
| K1 · the label a client draws | **The extension's `id` from its `orrery.toml`**, with the package's description where a client shows more. | §K |
| L1 · where the limits live | **In `config.toml`**, as config keys. | §Caps |
| B2 · `provider.before` | **In this first set, not later.** Request options only, capped. | §B |
| C3 · `context.compact`'s parameters | **`upto`, `focus`, and `instructions`**: text that steers what the summary keeps and drops. | §C |
| Compaction is a checkpoint | **Already so, and kept.** After a compaction, nothing before it reaches the model. It stays in the session, and is never deleted. The compaction's cost, its price included, is stored with it. | §C |
| G1 · a searchable tool | **It must be found by a search first.** | §G |
| D1 · spend when no run pays | **No limit unless one is configured**, as main's budget (decision 0029). | §Caps |
| F1 · session search | **Deferred.** It was search over the session's own past messages, not tools; nothing needs it yet. | §F |
| H1 · reserved keys | **Esc, ^C, ^D, Enter and Tab are the host's.** | §H |

No earlier decision records memory or compaction as tools: when these are settled, the decision
says so for the first time.

## A. Where a call runs, and what happened

**Decision to take.** Every call the host makes to an extension says where it runs: session,
branch, turn and agent. An extension can ask about its session. The event bus grows four kinds
— session, turn, tool, context — published by core, observe-only and lossy as today. An extension
may declare in its offers the kinds it subscribes to; the host then starts it when a session
opens, in the background after the first draw.

```rust
// orrery-ext-api/src/wire.rs
/// Where a call runs. On every host→guest call; absent from an older host.
#[non_exhaustive]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CallAt {                                   // new
    pub session: SessionId,
    pub branch: BranchId,
    /// The turn, while one runs.
    pub turn: Option<TurnId>,
    /// `main`, or a spawned agent's id.
    pub agent: String,
}
// CallParams, PolicyCheckParams, RouterRouteParams each gain:
//     #[serde(default)] pub at: Option<CallAt>,

/// Guest → host: what session this is. Answers `SessionInfo`.
pub const SESSION_INFO: &str = "session/info";        // new

#[non_exhaustive]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionInfo {                              // new
    pub session: SessionId,
    pub branch: BranchId,
    pub workspace: String,
    pub profile: String,
    pub model: String,
    /// The window this model runs at (decision 0070).
    pub window: u64,
    /// What the last pass used of it; `None` before the first.
    pub used: Option<u64>,
}

// orrery-ext-api/src/events.rs — EventKind becomes #[non_exhaustive] and grows:
//     /// A session opened, resumed or closed.
//     Session,
//     /// A turn started or settled: its usage and how it ended.
//     Turn,
//     /// A tool call started or settled: tool, outcome kind, duration, parent call — never its output.
//     Tool,
//     /// The context was compacted, or turns were left out of it.
//     Context,

// OffersWire gains:
//     /// Bus kinds this extension subscribes to as soon as a session opens.
//     #[serde(default)] pub subscribes: Vec<EventKind>,
```

- **Context API:** `session.info`. **TS:** `await ctx.session.info()`;
  `defineExtension({ subscribes: ["turn", "tool"] })` with the existing `ctx.events.subscribe`.
- **Why this way.** Pi's notification events are what the bus is for (0014 §5); making them
  gates would put a process on the loop's path for no verdict. `CallAt` makes the session
  explicit whether a process serves one session or many.
- **Cost.** Nothing on the loop: publishing never waits (`events.rs`). Payloads are ids, counts
  and outcome kinds; bodies are read on demand (F). A declared subscriber costs one process start
  per session — behind an antivirus, seconds on a cold start
  ([0071](../decisions/0071-the-tui-opens-before-extensions-are-up.md)) — so it starts after the
  first draw, four at a time.

## B. Interceptors from a process

**Decision to take.** An extension may register interceptors at five points from its own
process: `tool.before`, `tool.after`, `context.build`, `memory.recall` and `provider.before`. In-process
interceptors stay sync, as translation #1 makes them; one from a process is **async with a
timeout** — the "one async adapter, at the host boundary" translation #1 names — awaited as a
stage after the in-process chain at the same phase. Each is declared in the offers with a filter,
so the host calls only matching ones. One that can deny fails closed, like a policy; one that only
rewrites fails open. Every Deny, Rewrite and Handled is audited. The chain still runs before the
policy check, so a rewritten input is checked like any other. Rules that can be data are data.
`provider.before` changes request options only: what the model is sent goes through the builder,
where it is recorded (R15). `turn.start` comes later.

```rust
// orrery-ext-api/src/intercept.rs — new
/// A kernel phase a process may intercept. The payload is the kernel's own type, so a
/// `tool.before` handler cannot answer with a model request (translation #2).
pub trait WirePhase: 'static {
    /// The kernel's name: `tool.before`.
    const NAME: &'static str;
    type Payload: Serialize + DeserializeOwned + Send + Sync;
    const ALLOWS_DENY: bool;
}
pub struct ToolBefore;     // Payload = ToolInput                          deny · rewrite · handled
pub struct ToolAfter;      // Payload = ToolSettled { tool, input, outcome } rewrite
pub struct ContextBuild;   // Payload = ContextPass { view, edits }         rewrite: more edits (§C)
pub struct MemoryRecall;   // Payload = Vec<RecalledEntry>                  rewrite: filter, redact
pub struct ProviderBefore; // Payload = RequestOptions                      rewrite: options only
// Later: TurnStart (TurnInput).

/// What `provider.before` may change: the request's options, never its messages or tools.
#[non_exhaustive]
pub struct RequestOptions {                          // new; the fields to settle with the provider layer
    pub max_output_tokens: Option<u64>,
    /// As an agent definition spells it.
    pub effort: Option<String>,
    /// Where the provider may cache, within the stable prefix only.
    pub cache: CacheHints,
    /// Attachments to leave out of this request, by message: an image the model no longer needs.
    pub omit_attachments: Vec<EntryId>,
}

/// One interceptor an extension answers itself.
#[async_trait]
pub trait InterceptorHandler<P: WirePhase>: Send + Sync {
    async fn run(&self, at: &CallAt, payload: P::Payload) -> Verdict<P::Payload>;
}

/// What an interceptor does, declared at registration as the kernel's `can_deny` is: it decides
/// where it runs when several share a phase (below).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum InterceptMode {                             // new
    /// May rewrite (and may deny while it does): runs in the chain, in layer order.
    Rewrite,
    /// Only allows or denies: runs with the other gates, in parallel, after the chain.
    Gate,
}

/// Which calls reach it. The host evaluates it, so an unmatched call costs no round trip.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct InterceptFilter {
    /// Tool globs, as a scope's `tools`. Empty: every tool.
    pub tools: Vec<String>,
    /// Agents: `main`, a persona glob. Empty: every agent.
    pub agents: Vec<String>,
}

/// Rules the host applies in process (0067 §1): no call at all.
#[non_exhaustive]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum InterceptRule {
    /// Refuse calls to these tools, saying why.
    Refuse { tools: Vec<String>, reason: String },
    /// Fill an input field the model left out: `/timeout` on `builtin.bash`.
    Default { tool: String, pointer: String, value: Value },
}

impl ExtCtx {
    pub fn interceptor<P: WirePhase>(
        &self,
        name: &str,
        mode: InterceptMode,
        filter: InterceptFilter,
        handler: Arc<dyn InterceptorHandler<P>>,
    ) -> Result<Disposer, RegisterError>;
    pub fn intercept_rule(&self, rule: InterceptRule) -> Result<Disposer, RegisterError>;
}

// wire.rs
// HookWire { kind: "policy" | "router" | "interceptor", name,
//            #[serde(default)] phase: Option<String>, #[serde(default)] mode: Option<InterceptMode>,
//            #[serde(default)] filter: Option<InterceptFilter> }
// OffersWire gains `rules: Vec<InterceptRule>`.
/// Host → guest: one of its interceptors, `{name, phase, at, payload}` → `{verdict}`.
pub const INTERCEPTOR_RUN: &str = "interceptor/run";  // new

// orrery-kernel: the in-process chain stays sync. At each of the five points the turn then awaits
// the remote stage — same Verdict, same audit — before the policy check (tool.before), the append
// (tool.after), the request (context.build, provider.before) or the `Recalled` row (memory.recall).
```

- **Manifest.** Seeing every matching tool input, or rewriting results, is a privilege: a new
  aspect `intercept`, `[requires] intercept = ["tool.before:builtin.bash"]`, shown at install.
- **TS.** `defineExtension({ interceptors: { "tool.before": { name, mode: "gate", tools: ["builtin.bash"], run } }, rules: [...] })`;
  `run` resolves `{ continue: true }`, `{ rewrite }`, `{ deny }` or `{ handled }`.
- **Why this way.**
  - It reuses `Verdict`, the phase names and the chain's order instead of inventing a second hook
    system.
  - `context.build` is reached through edits by entry id (§C), never the whole draft: that is too
    heavy to send every pass, and a change must be recordable.
  - `memory.recall` matters once automatic recall exists. While memory is tools only, its results
    already pass `tool.after`.
  - `session.start`, `turn.end` and `tool.resolve` stay events (§A). `context.compact` is a part (§C).
- **Cost.** One round trip per matching interceptor, under its deadline. Filters and rules keep
  it off unrelated calls.

### Several interceptors on one phase

The two references differ:
- **Claude Code** runs every matching hook **in parallel**. It folds their decisions — `deny` over
  `defer` over `ask` over `allow` — while an `updatedInput` replaces the whole input, with no rule
  for two of them. Hooks marked `async` run in the background, and their decisions are ignored.
- **Pi** runs handlers **one after another** in load order, each seeing the previous result, and
  stops at the first block.

Ours takes each where it is safe:

1. **Rewrites chain** in layer order — closest first, as the in-process chain already orders —
   each seeing the payload the previous one returned. The outcome is deterministic, and no
   rewrite is lost to a race. A Deny anywhere in the chain stops it at once, as the in-process
   chain does: the call will not run, so nothing after it needs to see it.
2. **Gates run in parallel** after the chain, on the payload the rewrites left. Any Deny wins;
   the first by layer order gives the reason. Then core's policy check, as today.
3. **Watchers are the bus** (§A): never awaited, unable to change anything — Claude Code's
   `async`. One that must react later sends input (`run/send`, §E), as Claude Code's
   `asyncRewake` does.
4. **A deadline per interceptor, and one per phase.** Together a phase's interceptors take at most
   the phase's budget. One that has not answered by then has timed out: a gate denies, a rewrite is
   skipped, and the log names it.
5. **A cap per phase** on interceptors from processes, refused at registration with a message
   naming the limit and its key (§Caps).
6. **Parallel tool calls** each run their own chain. An extension answers concurrent
   `interceptor/run` requests, and the supervisor caps how many it has in flight.

## C. Context, memory and compaction

**Decision to take.** The context the kernel builds stays the default — today's assembly,
`turn.rs:1405-1460` — and four parts get a contract, a core default and an override chosen in
config:

| Part | Core default | Override | Config |
|---|---|---|---|
| Context builder | the kernel's assembly, in process | shapes the history part of each pass | `context = "<name>"` |
| Context sections | none | per-pass text after the cache breakpoint; several compose | declared by the extension |
| Memory | **none, and none built now**: the contract only | a memory extension that implements core's memory tools, and later may recall on its own | `memory = "<name>"` |
| Compactor | **summarise with the `summariser` role** | another compaction, for the kernel at overflow and for the `context.compact` tool | `compactor = "<name>"` |

Core keeps, whatever builder runs:
- the system sections and their order;
- the tool descriptors (the visible set);
- the cache breakpoint;
- the newest input;
- the fit check;
- the recording.

A builder returns **edits by entry id**, which the kernel applies after the breakpoint only and
records as a new `context.edit` session entry. The session then shows and replays what the model
was sent.

### Memory reaches the agent as tools

Everything is a tool ([0020](../decisions/0020-everything-is-a-tool.md)), and memory is too:
**memory is the memory tools**. Core defines them — names, inputs, outputs — so an agent's prompt
and skills do not change when the implementation does (invariant 4: core names a capability, not
an implementation). The memory extension chosen with `memory = "<name>"` implements them:

| Tool | Does | Aspect |
|---|---|---|
| `memory.save {text, scope}` | keep something | `mem.write(<scope>)` |
| `memory.search {query, scope?}` | find what was kept | `mem.read(<scope>)` |
| `memory.forget {id}` | drop it | `mem.write(<scope>)` |

With no memory extension chosen the tools are not offered, and nothing changes for anyone.

Automatic recall stays in the contract as an optional method, unused until a memory extension
implements it: it adds what it judges relevant at turn start, recorded as `Recalled` rows (plan 12).
That keeps the later choice open without a second contract: memory the agent pulls, memory the
harness pushes, or both.

### Compaction happens two ways

A model cannot ask to compact once its request no longer fits: the provider refuses the request
before the model sees anything. So compaction keeps its automatic path and gains a tool, both
answered by the same compactor:

- **At overflow** the kernel calls the compactor, as translation #8 says: async, cancellable,
  charged to the turn.
- **On request** the model may call `context.compact {upto?, focus?, instructions?}` before it
  overflows, as a model that manages its own context does:
  - `upto`: the last entry the summary stands in for;
  - `focus`: what it must keep;
  - `instructions`: text added to the summariser's prompt for this one compaction — what to keep,
    what to drop, how to organise it.

**A compaction is a checkpoint**, as the session store already makes it
([`algebra.rs`](../../core/crates/orrery-session/src/algebra.rs), 0006 §3). After it, nothing
before it reaches the model — "replaced in the *view*, not in the store. The rows are still
there." Every builder, section and interceptor sees the branch from the last compaction on. The
compaction's `Summary` row keeps what producing it cost, its price included, and that cost counts
toward the turn's.

The default compactor summarises with the `summariser` role. Its prompt, model and effort are the
user's to set, with what already exists: an agent definition and a role binding, or a persona
file ([0013](../decisions/0013-agent-personas-from-files.md)).

```toml
[agents.summariser]
model = "anthropic:claude-haiku-5-5"
effort = "low"
prompt = "Summarise the conversation for a model that will continue it. Keep decisions, file paths and open tasks."

[roles]
summariser = "summariser"
```

```rust
// orrery-ext-api/src/context.rs — new

/// Shapes the history part of each pass. Selected with `context = "<name>"`.
#[async_trait]
pub trait ContextBuilderHandler: Send + Sync {
    async fn build(&self, at: &CallAt, view: ContextView) -> Vec<ContextEdit>;
}

/// The branch from its last compaction on, as entries, newest last — nothing before the
/// checkpoint. Previews, not bodies (a builder reads a body with `session/read`). `since` is the
/// last entry it was shown; the branch is append-only between passes, so only what follows is new.
#[non_exhaustive]
pub struct ContextView {
    pub entries: Vec<EntryRef>,
    pub since: Option<EntryId>,
    /// What history may take this pass.
    pub budget: TokenBudget,
}
#[non_exhaustive]
pub struct EntryRef { pub id: EntryId, pub kind: String, pub tokens: u64, pub preview: String }

/// One change to what this pass sends. Applied after the cache breakpoint; recorded.
#[non_exhaustive]
pub enum ContextEdit {
    /// Leave these entries out.
    Omit { entries: Vec<EntryId> },
    /// Send this text in place of these entries.
    Replace { entries: Vec<EntryId>, text: String },
    /// Add a message after this entry.
    Insert { after: EntryId, text: String },
}

/// A per-pass section of the volatile suffix. Data first: `from_state` names one of the
/// extension's own state keys, read each pass with no call. Otherwise the host asks
/// `context/section` under a short deadline.
#[non_exhaustive]
pub struct ContextSectionDecl { pub name: String, pub from_state: Option<String> }
#[async_trait]
pub trait ContextSectionHandler: Send + Sync {
    async fn render(&self, at: &CallAt) -> Option<String>;
}

/// What a `context.build` interceptor is handed (§B): the view, and the edits made so far.
#[non_exhaustive]
pub struct ContextPass { pub view: ContextView, pub edits: Vec<ContextEdit> }   // new

/// The memory tools, as a memory extension implements them. Chosen with `memory = "<name>"`.
/// Defined now; none is built. The first three methods answer `memory.save`, `memory.search` and
/// `memory.forget`, each call already policy-checked against its scope (`mem.read`, `mem.write`).
#[async_trait]
pub trait MemoryHandler: Send + Sync {
    async fn save(&self, at: &CallAt, scope: MemScope, entry: MemEntry) -> Result<MemId, String>;
    async fn search(&self, at: &CallAt, query: RecallQuery) -> Vec<RecalledEntry>;
    async fn forget(&self, at: &CallAt, id: MemId) -> Result<(), String>;
    /// Automatic recall at turn start, within the profile's allowance, recorded as `Recalled`
    /// rows. Optional: a memory extension that does not push answers nothing.
    async fn recall(&self, _at: &CallAt, _query: RecallQuery) -> Vec<RecalledEntry> {
        Vec::new()
    }
}

/// A compaction: async, cancellable, charged to the turn (translation #8). Selected with
/// `compactor = "<name>"`; the default summarises with the `summariser` role. Answers the kernel
/// at overflow and the `context.compact` tool alike.
#[async_trait]
pub trait CompactorHandler: Send + Sync {
    async fn compact(&self, at: &CallAt, plan: CompactPlan) -> Result<Compacted, String>;
}
// CompactPlan gains, from the tool: `focus: Option<String>` (what to keep) and
// `instructions: Option<String>` (added to the summariser's prompt for this compaction).

impl ExtCtx {
    pub fn context_builder(&self, name: &str, h: Arc<dyn ContextBuilderHandler>) -> Result<Disposer, RegisterError>;
    pub fn context_section(&self, decl: ContextSectionDecl, h: Option<Arc<dyn ContextSectionHandler>>) -> Result<Disposer, RegisterError>;
    pub fn memory(&self, name: &str, h: Arc<dyn MemoryHandler>) -> Result<Disposer, RegisterError>;
    pub fn compactor(&self, name: &str, h: Arc<dyn CompactorHandler>) -> Result<Disposer, RegisterError>;
}
// Host → guest: `context/build`, `context/section`, `memory/save`, `memory/search`,
// `memory/forget`, `memory/recall`, `compactor/compact`.
// HookWire kinds `context`, `section`, `memory`, `compactor`.

// orrery-kernel — the defaults get names; behaviour is unchanged until a key says otherwise.
pub trait ContextBuilder: Send + Sync { /* today's assembly, as `KernelContext` */ }   // new
pub struct SummaryCompactor;  // new: one call to the `summariser` role's model per compaction

// Core's tools: `memory.save`, `memory.search`, `memory.forget` (offered only when a memory
// extension is chosen) and `context.compact` (offered only when a compactor exists).

// orrery-session: EntryKind gains `context.edit` — which edits a builder made to which pass.
```

- **TS.** `defineExtension({ contextBuilder: { name, build }, contextSections: [{ name, fromState }], memory: { name, save, search, forget }, compactor: { name, compact } })`.
- **Why this way.**
  - Edits by id keep replies small, keep the builder out of what core owns (tools, system,
    input), and are what the session can record (invariant 7).
  - The after-breakpoint rule keeps the provider's cache (plan 12: "a memory provider injecting
    near the top would invalidate the cache every pass").
  - Memory as tools makes the agent decide, the way everything else it does is a tool. Core
    owning the tool names keeps prompts stable whichever memory extension is chosen. The optional
    recall keeps the "harness pushes" route open without a second contract.
  - Compaction is a chosen part rather than a hook that cancels ours: invariant 8 says one
    binding wins. The tool adds the model's own timing, and cannot replace the automatic path.
  - The summariser override is configuration that already exists: roles bind to agents, and
    agents carry a prompt, a model and an effort.
  - Sections compose because several extensions add context at once. The builder does not
    compose: there is one.
- **Cost.**
  - **Default:** zero round trips.
  - **A builder:** one per pass, sending only new entries' previews.
  - **Sections from state:** zero.
  - **A section handler:** one per pass, under a short deadline.
  - **Memory tools:** a call each time the model uses one. Nothing when no memory extension is
    chosen.
  - **The compactor:** one model call at overflow, or when the model asks; charged to the turn and
    counted against the model-call cap (§Caps).

## D. Model calls

**Decision to take.** An extension — from a tool, an interceptor, a timer — may ask the host for
one completion: `model/complete`, generalising `judge/complete` beyond graders. It is a **model**
call: one completion, no tools, no turn of its own. An agent with tools is `agents/spawn`, which
takes the same model reference.

- **By default it uses the caller's model:** the model of the agent whose turn or tool call led
  here (`CallAt.agent`). That is main's when main called the tool, or a sub-agent's when one did.
- **It can name another**, three ways:
  - from its own settings — `[extensions.<id>] model = "…"`, which the user sets;
  - from a role — `summariser`, whatever the user bound it to (a cheaper model for summaries);
  - as a `provider:model` its manifest asked for.
- **When that model cannot be called** — not configured, not granted, its provider down — the
  call falls back to the caller's model unless it asked to fail. The answer says which model
  answered and why.
- **Options:** a system prompt, effort (as agent definitions spell it), an output ceiling,
  streaming.
- **The host signs, sends, audits and charges it:** to the run that caused it, or to the
  extension's own allowance when no run is going. The key never leaves the host.
- **The call is drawn and recorded** as the extension's own segment, under the call that caused
  it (§K).

The TS SDK gains `agents.spawn` and `agents.join`, which Rust already has. An "auditor" is a
spawned agent, never a hidden session.

```rust
// orrery-ext-api/src/wire.rs
pub const MODEL_COMPLETE: &str = "model/complete";   // new — guest → host
pub const MODEL_EVENT: &str = "model/event";         // new — host → guest notification, when streamed
pub const MODEL_LIST: &str = "model/list";           // new — the models it may name

#[non_exhaustive]
pub struct ModelCallParams {                         // new
    #[serde(default)] pub model: ModelRef,
    pub system: Option<String>,
    pub messages: Vec<Message>,
    /// As an agent definition spells it: `low`, `medium`, `high`.
    pub effort: Option<String>,
    pub max_output_tokens: Option<u64>,
    #[serde(default)] pub stream: bool,
    #[serde(default)] pub fallback: Fallback,
}

/// Which model. The host resolves it to one this extension may call.
#[non_exhaustive]
#[derive(Default)]
pub enum ModelRef {                                  // new
    /// The caller's: the agent whose turn or tool call led here.
    #[default]
    Caller,
    /// The session's main model, whoever called.
    Session,
    /// One of this extension's own settings: `{ config: "model" }` reads `[extensions.<id>].model`.
    /// Unset falls back.
    Config { key: String },
    /// Whatever a role is bound to: `summariser`, `verifier`.
    Role(Role),
    /// A `provider:model` that `[requires] model` names.
    Named(String),
}

/// When the model asked for cannot be called.
#[non_exhaustive]
#[derive(Default)]
pub enum Fallback {                                  // new
    /// Use the caller's model, and say so in the reply.
    #[default]
    Caller,
    /// Fail, naming why.
    Fail,
}

#[non_exhaustive]
pub struct ModelCallReply {                          // new
    pub events: Vec<ModelEvent>,
    pub usage: Usage,
    /// The model that answered, as `provider:model`.
    pub model: String,
    /// Why it is not the one asked for, when it is not.
    pub fell_back: Option<String>,
}

impl ExtCtx {
    pub async fn complete(&self, params: ModelCallParams) -> Result<ModelCallReply, String>;
    /// One of this extension's own settings — what `ctx.config` already holds, as the context-API
    /// call `config.get`, the same in every runtime.
    pub fn config_get(&self, key: &str) -> Option<Value>;              // new name, existing data
}
```

- **Manifest and config.**
  - A new aspect `model`: `[requires] model = ["caller", "summariser", "openai:gpt-5"]`, shown at
    install, a token per call.
  - `[extensions.<id>] model` is the extension's own key: it documents it, and the user sets it.
  - `[extensions.<id>] maxUsd` caps what it spends when no run pays. Unset means no limit, as
    main's budget is unset by default (decision 0029); every call is still audited and counted in
    the session's cost.
- **Context API:** `model.complete`, `model.list`, `config.get`, `agents.spawn`, `agents.join`.
  **TS:** `await ctx.model.complete({ model: { config: "model" }, system, messages, effort: "low" })`,
  `ctx.config.get("model")`.
- **Why this way.**
  - The key never leaves the host: invariant 2, and option (b) of 0066 open question 1. Pi's
    key-borrowing is exactly what this replaces.
  - The caller's model is the right default: the person chose it for this work. A sub-agent on a
    cheaper model keeps its extension calls cheap too.
  - Roles and per-extension settings put the choice of a cheaper model where it belongs: with the
    user, in config (0003).
  - A fallback that says so beats both a silent switch and a failed tool.
  - One token per call (invariant 1); charged like any spend (invariant 6, decision 0029).
  - `judge/complete` already proves the shape.
- **Cost.** The same hops a direct call has.

## E. Driving the run

**Decision to take.**
- **One way to send.** An extension sends input to the session's run exactly as a client does:
  `run/send`, with the client's `run.send` params (`UserInput`, `SendTarget`), plus how the
  thread shows it. Its source is `InputSource::Extension`; the answer is the existing
  `SendResult`.
- **The driver** crosses the wire as a hook kind, its meaning unchanged.
- **Timers** are held by the host, so an extension can be parked while one waits; a timer may
  take a hold on the run.
- Nothing returns "continue".

```rust
// orrery-ext-api/src/wire.rs
pub const RUN_SEND: &str = "run/send";               // new — guest → host, answers SendResult
pub const RUN_STATUS: &str = "run/status";           // new — answers RunStatusReply

#[non_exhaustive]
pub struct RunSendParams {                           // new
    pub input: UserInput,
    /// steer · queue · inject, as today.
    #[serde(default)] pub target: SendTarget,
    /// How the thread shows it. Never as the person's (decision 0053).
    #[serde(default)] pub shown: Shown,
    /// `main` when absent, or one of the agents this extension spawned (decision 0032 §2).
    #[serde(default)] pub to: Option<String>,
}

/// How input an extension sent is shown.
#[non_exhaustive]
#[derive(Default)]
pub enum Shown {                                     // new
    /// As a message from the extension, named.
    #[default]
    Message,
    /// A one-line lead in its place, as a turn nobody typed is shown.
    Lead { text: String },
    /// Not drawn; still in the session log and the audit.
    Hidden,
}

pub struct RunStatusReply { pub state: RunState, pub pending: u32 }   // new; RunState moves to proto

/// Host → guest: `DriverHandler::after_task`, unchanged, over the wire (HookWire kind "driver").
/// No answer in time is `None`: the run ends as it would have, and says why.
pub const DRIVER_AFTER_TASK: &str = "driver/afterTask";             // new
pub struct DriverAfterTaskParams { pub name: String, pub at: CallAt, pub last: String, pub tasks: u32 }
pub struct DriverAfterTaskReply { pub next: Option<UserInput> }

pub const TIMER_SET: &str = "timer/set";             // new — guest → host, answers { timer }
pub const TIMER_CANCEL: &str = "timer/cancel";       // new
pub const TIMER_FIRED: &str = "timer/fired";         // new — host → guest; starts a parked guest

#[non_exhaustive]
pub struct TimerSetParams {                          // new
    pub after_ms: u64,
    /// Given back when it fires.
    pub tag: String,
    /// Hold the current run until it fires or is cancelled (0008: "a timer" is a hold).
    #[serde(default)] pub hold: bool,
}

impl ExtCtx {
    pub async fn send(&self, params: RunSendParams) -> Result<SendResult, String>;
    pub async fn run_status(&self) -> RunStatusReply;
    pub async fn timer(&self, params: TimerSetParams) -> Result<TimerId, String>;
}
```

- **Manifest.** A new aspect `run.send`, shown at install: sending into the person's main agent
  is a privilege. Its own spawned agents need no new grant.
- **Context API:** `run.send`, `run.status`, `timer.set`, `timer.cancel`. **TS:**
  `await ctx.run.send({ input, target: "queue", shown: { lead: "goal checkpoint" } })`,
  `await ctx.timer.set({ afterMs, tag, hold })`.
- **Why this way.**
  - There is one send for the person, a client, an agent and an extension: 0008 §3, "every
    message goes through core".
  - `SendTarget` already has the three targets Pi spells `deliverAs`.
  - `Shown` keeps an extension from posing as the person (0053, invariant 12).
  - The run's single budget bounds every source (invariant 6).
- **Cost.** Negligible. Timers live in the host; a parked extension costs nothing while it waits.

## F. Session data

**Decision to take.** Extensions read and add to the session through the host, as
[plan 39](../plans/39-every-extension-a-process.md)'s "Later" planned and
[0006](../decisions/0006-session-event-thread.md) designed:
- **Read** the current branch, paged and read-only.
- **Append `ext.message`:** content the model sees from the next pass, written by the kernel on
  the extension's behalf under `session.write`.

`ext.state` stays `state/set`.

**Search is deferred** (F1). It would be full-text search over the session's own past messages —
what was said before a compaction checkpoint, say — not over tools (that is §G's search, limited
to what the caller may call). Nothing needs it yet. The sketch below keeps its shape, scoped as
every read is: an agent finds only what its own branch holds, never a sibling's (invariant 7).

```rust
// session/read: `grade` becomes optional. Without it, this session's current branch.
pub struct SessionReadParams {
    #[serde(default)] pub grade: Option<u64>,        // was required
    #[serde(default)] pub branch: Option<BranchId>,
    /// After this entry; absent means from the last compaction.
    #[serde(default)] pub after: Option<EntryId>,    // new
    #[serde(default)] pub limit: Option<u32>,        // new
}
// SessionReadReply gains `next: Option<EntryId>`; large bodies come as previews and blob hashes.

/// Guest → host: 0006's `ext.message`, written by the kernel.
pub const SESSION_APPEND: &str = "session/append";   // new
#[non_exhaustive]
pub struct SessionAppendParams { pub text: String, #[serde(default)] pub shown: Shown }

/// Later, not in this round (F1): 0006's full-text index over the caller's own branch.
pub const SESSION_SEARCH: &str = "session/search";   // new, deferred
#[non_exhaustive]
pub struct SessionSearchParams { pub query: String, pub limit: u32 }
```

- **Manifest.** Aspects `session.read` and `session.write` (0006 names the second).
- **Context API:** `session.read`, `session.append` (`session.search` later). **TS:**
  `ctx.session.read({ after, limit })`, `ctx.session.append({ text })`.
- **Why this way.**
  - Sessions are reached only through the host (0066 §10).
  - Model-visible content is an entry the kernel writes, so it is recorded by construction
    (invariant 7).
  - One token per write (invariant 1).
- **Cost.** Paged reads and previews.

## G. Tools the model is offered

**Decision to take.**
- **Hide and show.** An extension may hide tools from the visible set for this session, and show
  again what it hid. It can never show what the visible set excludes.
- **Selection is a part.** How the visible set is offered to the model becomes a part:
  - **Core default:** declare every visible tool, as today.
  - **Override:** chosen in config, it decides which visible tools are declared and which are
    only reachable through core's tool search.

```rust
pub const TOOLS_HIDE: &str = "tools/hide";           // new — `{ tools: [globs] }` → the visible set now
pub const TOOLS_SHOW: &str = "tools/show";           // new — lifts only this extension's own hides

/// How the visible set is offered. Selected with `[tools] selector = "<name>"`. Both lists are
/// subsets of the visible set; the kernel drops anything else.
#[async_trait]
pub trait ToolSelectorHandler: Send + Sync {         // new
    async fn select(&self, at: &CallAt, visible: &[ToolDescriptor]) -> ToolSelection;
}
#[non_exhaustive]
pub struct ToolSelection {                           // new
    /// Declared to the model.
    pub declared: Vec<String>,
    /// Not declared; callable once the model finds it with core's tool search.
    pub searchable: Vec<String>,
}
impl ExtCtx {
    pub fn tool_selector(&self, name: &str, h: Arc<dyn ToolSelectorHandler>) -> Result<Disposer, RegisterError>;
}
```

- **Context API:** `tools.hide`, `tools.show`. **TS:** `ctx.tools.hide(["mcp.github.*"])`;
  `defineExtension({ toolSelector: { name, select } })`.
- **Why this way.** A role never widens the step's grant (invariant 8), and the visible set is
  core's. The search tool is core's too, so search can never reveal a tool outside it.
- **Cost.**
  - **Default:** zero.
  - **A selector:** one round trip per turn.
  - **The cache:** tool descriptors sit in the stable prefix, so a change re-bills the prompt
    once. Selection happens at turn boundaries, never mid-pass.
  - **The saving:** deferred tools shrink every prompt.

## H. Asking and telling the person

**Decision to take.**
- **`person/ask` grows kinds:** choose (one or many), confirm, text (one line or several), and
  form.
- **Notify and status:** `ui/notify` and `ui/status` ask the host to show something in its own
  chrome, labelled with the extension.
- **Keys are data:** declared in the manifest, each runs a command, and config can override them.
- **No custom terminal components.**

```rust
// PersonAskParams gains `kind`; absent keeps today's behaviour (choices, else free text).
#[non_exhaustive]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum AskKind {                                   // new
    Choose { choices: Vec<String>, #[serde(default)] many: bool },
    Confirm { #[serde(default)] detail: Option<String> },
    Text { #[serde(default)] placeholder: Option<String>, #[serde(default)] multiline: bool },
    /// Several fields, drawn as the `form` surface.
    Form { fields: Vec<FormField> },
}
// The answer stays a string, or JSON for `many` and `Form`. Non-interactive: refused, saying why (0023).

pub const UI_NOTIFY: &str = "ui/notify";             // new — the host's toast, labelled
pub struct UiNotifyParams { pub level: NotifyLevel, pub text: String }   // level: info · warn · error
pub const UI_STATUS: &str = "ui/status";             // new — one status-line segment, latest only
pub struct UiStatusParams { pub key: String, pub text: Option<String> }  // None clears it

// Manifest, keys as data: a key runs a command, and a command is a tool call (decision 0020).
//   [[provides.keys]]
//   key = "ctrl+alt+f"
//   command = "fleet"
// Config overrides: `[keys] "ctrl+alt+f" = "<command>"`. A key the host owns is refused at install.
```

- **Context API:** `person.ask`, `ui.notify`, `ui.status`. **TS:** `ctx.person.ask({ kind: "confirm", question })`,
  `ctx.ui.notify("info", text)`, `ctx.ui.status(key, text)`.
- **Why this way.** Tier 1 chrome is the host's (invariant 12,
  [0042](../decisions/0042-required-elements-no-fallback.md)): the extension asks, the host draws.
  Layout, keys and states are ours to declare. Pi's `ctx.ui.custom`, widgets and editor
  replacement have no equivalent on purpose (0002; 0037 §7).
- **Cost.** A notify is fire-and-forget on the stream; status segments are coalesced.

## I. MCP

**Decision to take.**
- **Core keeps the safety:** a server's `mcp.<server>` id, its grant, the policy check, the
  audit, and `list_changed` reconciliation.
- **The connector becomes a part:**
  - **Core default:** today's `orrery-mcp`, gaining streamable HTTP, SSE and OAuth.
  - **Override:** chosen in config.
- **New capabilities:**
  - Prompts become commands, and resources become readable.
  - Sampling goes through `model/complete` (D) and elicitation through `person/ask` (H), both
    under the server's grant.
- **Extensions may declare servers** (`[provides] mcp`, wired). Servers stay config keys.

```rust
/// The connection to MCP servers. Core registers what it lists as `mcp.<server>` and checks every
/// call; the connector connects, lists and carries. Selected with `[mcp] connector = "<name>"`.
#[async_trait]
pub trait McpConnectorHandler: Send + Sync {         // new
    async fn connect(&self, server: &McpServerDecl) -> Result<McpLink, String>;
    async fn tools(&self, link: &McpLink) -> Result<Vec<ToolDescriptor>, String>;
    async fn call(&self, link: &McpLink, tool: &str, input: Value, at: &CallAt) -> Outcome;
    async fn prompts(&self, link: &McpLink) -> Result<Vec<McpPrompt>, String>;
    async fn resources(&self, link: &McpLink) -> Result<Vec<McpResource>, String>;
    async fn disconnect(&self, link: McpLink);
}
impl ExtCtx {
    pub fn mcp_connector(&self, name: &str, h: Arc<dyn McpConnectorHandler>) -> Result<Disposer, RegisterError>;
}
// Config, beside command/args:
//   [mcp_servers.<name>] url = "…", headers = { … }, oauth = true, deferred = true
// OAuth tokens are runtime state the host keeps (decision 0003), never the connector's.
```

- **Why this way.** `orrery-mcp`'s own rules stay core's: namespaced like everything, behind the
  same policy, the connection lifecycle core's. The transport is what varies between
  implementations, so it is the replaceable part. That is decision 0009's split applied to MCP.
- **Cost.** The default stays in process. An override adds one hop per MCP call. A
  tool-metadata cache, like the offers cache, lets lazy servers list their tools without a
  handshake at session start.

## J. One API in every runtime

**Decision to take.** `harness/protocol/context-api.json` lists every extension call, not ten.
Each method above is added there first, then to the Rust SDK and `@getorrery/ext` in the same
change, with its binding test (0016), its `docs-site/extend` page and a conformance fixture.
Host-to-guest calls (interceptor, driver, context, section, memory, compactor, selector,
connector) are listed too, marked `"host": true`, so a binding that cannot answer one fails its
test. This one comes first: it is cheap, and it stops the Rust and TS SDKs drifting again.

## K. Who produced a message

**Decision to take.** Every message in a session says who produced it. The spelling is the one the
inbox already records (`inbox.sent`'s `source`: `person`, `agent:<id>`, `ext:<id>`) and decision
0020's callers use:

| Who | Origin |
|---|---|
| a person's message | `person` |
| what the main loop produced: the root, and the default | `main` |
| a sub-agent's | `agent:<id>` |
| an extension's model call or agent (§D) | `ext:<id>.model`, `ext:<id>.agent`, parented to the tool call or turn that caused it |
| input an extension sent (§E) | `ext:<id>`, drawn as its `Shown` says — never as the person's |

On the AG-UI stream this is AG-UI 1.0's own attribution, which
[decision 0072](../decisions/0072-stock-ag-ui-clients-work.md) left for later:
- an extension's call opens with `SUBAGENT_STARTED {subagentRunId, name: "ext-a.model", parentToolCallId}`;
- its events carry that `subagentRunId`;
- `SUBAGENT_FINISHED` closes it.

A client draws it as a nested block under the call that caused it, the way it draws a sub-agent.
The block shows the prompt and the answer, under a label made of two parts:
- the extension's `id` from its `orrery.toml` (`[extension] id`) and `model` or `agent`, for
  example `git · model`;
- the package's own description, where a client has room for more.

```rust
// orrery-proto: InputSource grows into the origin of any message.
#[non_exhaustive]
#[derive(Default)]
pub enum Origin {                                    // new — `InputSource`'s spelling, plus `main`
    Person,
    #[default]
    Main,
    Agent { id: String },
    Extension { id: String, via: Via },
}
#[non_exhaustive]
pub enum Via { Input, Model, Agent }                 // new

// orrery-session: TurnKind::User and TurnKind::Assistant gain
//     #[serde(default)] pub by: Origin,     // absent in an older session: `person` / `main`
// and an extension's model call is recorded as its own entry (prompt, answer, usage, origin),
// parented to the call that caused it.

// orrery-agui: SUBAGENT_STARTED / SUBAGENT_FINISHED, and `subagentRunId` on the segment's events.
```

- **Why this way.**
  - One vocabulary across the inbox, the callers, the session and the stream.
  - Standard AG-UI attribution instead of another CUSTOM event, so a stock client groups the
    events too.
  - The person's messages stay theirs (0053, invariant 12).
- **Cost.** A field per message, and two events per extension call.
- **Mockups.** The nested block is a visible change. The prototype mockups and every client move
  in the same change.

## Caps

Every bound is a key in `config.toml` with a default, and every refusal names its key. Invariant 6
requires it, and decision 0029 leaves main with no cap of its own by default. Writing the key by
hand does what any flow that sets it does (decision 0003). The new ones go in a `[limits]` table;
spend stays in `[budget]`.

| What | Key in `config.toml` | Default proposed |
|---|---|---|
| Runs an extension starts with no person's input in between | `limits.extensionRuns` | 3 |
| How long a hold may keep a run alive | `limits.holdMs` | 600000 |
| Interceptors from processes on one phase | `limits.interceptorsPerPhase` | 8 |
| One interceptor's answer | `limits.interceptorMs.<phase>` | `tool.before` 1000 · `tool.after` 2000 · `context.build` 2000 · `memory.recall` 2000 · `provider.before` 1000 |
| All of a phase's interceptors together | `limits.phaseMs.<phase>` | 3 × the single deadline |
| In flight per extension | `limits.inFlight` | 16 |
| Model calls an extension makes in one turn | `limits.modelCalls` | 8 |
| What an extension may spend when no run pays | `extensions.<id>.maxUsd` | none: no limit unless set (D1) |
| `provider.before` | — | request options only; message changes go through the builder (§C) |

## The new names at a glance

| Category | Wire | Rust (`ExtCtx` / trait) | TS (`@getorrery/ext`) | Config / manifest |
|---|---|---|---|---|
| A | `session/info`; `at` on calls; bus kinds | `session_info`; `CallAt` | `ctx.session.info`; `subscribes` | — |
| B | `interceptor/run` | `interceptor::<P>`, `InterceptorHandler`, `InterceptMode`, `intercept_rule` | `interceptors`, `rules` | `[requires] intercept`; `limits.*` |
| C | `context/build`, `context/section`, `memory/save · search · forget · recall`, `compactor/compact` | `context_builder`, `context_section`, `memory`, `compactor` | `contextBuilder`, `contextSections`, `memory`, `compactor` | `context`, `memory`, `compactor`; `[agents.summariser]`, `[roles] summariser` |
| D | `model/complete`, `model/event`, `model/list` | `complete`, `ModelRef`, `Fallback`, `config_get` | `ctx.model.complete`, `ctx.config.get`, `ctx.agents.spawn/join` | `[requires] model`; `[extensions.<id>] model · maxUsd` |
| K | `SUBAGENT_*`, `subagentRunId` | `Origin`, `Via` | — | — |
| E | `run/send`, `run/status`, `driver/afterTask`, `timer/*` | `send`, `run_status`, `timer`; `DriverHandler` | `ctx.run.send`, `ctx.timer.set`, `driver` | `[requires] run.send` |
| F | `session/read`, `session/append` (`session/search` later) | `session()` | `ctx.session.*` | `[requires] session.read · session.write` |
| G | `tools/hide`, `tools/show` | `tool_selector` | `ctx.tools.hide/show`, `toolSelector` | `[tools] selector` |
| H | `person/ask` kinds, `ui/notify`, `ui/status` | `AskKind` | `ctx.person.ask`, `ctx.ui.notify/status` | `[[provides.keys]]`, `[keys]` |
| I | — (in-process default) | `mcp_connector` | `mcpConnector` | `[mcp] connector`; `[mcp_servers.*] url · oauth · deferred` |
| J | — | — | — | `context-api.json` |

## Costs with everything installed

| Where | Default | With an override |
|---|---|---|
| Every pass | 0 round trips | builder 1 · each `context.build` and `provider.before` interceptor 1 · each section handler 1 (sections from state 0) |
| Every turn | 0 | tool selector 1 · driver 1 · automatic recall 1 (once a memory extension does it) |
| Every tool call | 0 | 1 per matching interceptor (`tool.before`, `tool.after`); gates in parallel |
| A memory tool | not offered | 1 to the memory extension |
| Overflow | one model call to the `summariser` role (new default) | an override compactor: 1 round trip plus its own calls |
| Session open | 0 | one process start per declared subscriber, after the first draw |

## Risks against what is already decided

| # | Risk | Rubs against | Proposed handling |
|---|---|---|---|
| R1 | The interceptor chain is sync by type; a remote stage makes the four phases async | translation #1; [plan 05](../plans/05-kernel-loop.md) | Keep the in-process chain sync. Add one awaited remote stage per phase after it, same `Verdict`, same audit. |
| R2 | Adding bus kinds breaks an exhaustive `match` on `EventKind` in a Rust extension | invariant 10 (manifests stay valid; Rust source compatibility is the SDK's semver) | Mark `EventKind` `#[non_exhaustive]` in the same change, before anyone depends on it more. |
| R3 | Two selection mechanisms exist: a config name (`driver`, `router`) and a manifest singleton (`[provides] memory`, `router`) — `router` is in both | invariant 3; 0003; the manifest's singleton rule | One rule: config names the implementation; `[provides]` only declares what can be chosen. The session store stays the linked exception (0066 §10). |
| R4 | Production runs no compactor: a summarising default changes every long session's behaviour and cost (memory stays off, as answered) | [0070](../decisions/0070-each-model-has-its-own-context-window.md) ("elides or compacts"); plan 16 (evals) | The summariser default is answered (C2). Measure its cost on the fixture and a local model first. Evals pin the compactor like any part. |
| R5 | A custom builder changes what the model sees, so replay must reproduce it | invariant 7; 0006 | A `context.edit` entry per changed pass. Core always sends the newest input and the system sections. |
| R6 | Rewrites, tool selection and request options can each break the prompt cache | `context.rs` assembly order; plan 12 | After-breakpoint only. Tool selection at turn boundaries. The existing `orrery.kernel.context` debug line extended to say what moved. |
| R7 | An extension can start runs from idle with timers and `run/send`; main has no cap by default | invariant 6; 0029 | A cap on runs an extension starts per session (config key). `run.send` shown at install. |
| R8 | A hold keeps a run alive, and main has no wall clock by default | 0008 §1; 0029 | A maximum hold duration (config key); a hold ends when the run is cancelled, as today. |
| R9 | `ModelRef::Named` and MCP OAuth tokens must never reach an extension | invariant 2; 0066 open question 1 | The host resolves and signs. A model the managed layer clamps is refused like any grant. |
| R10 | Plan 39's "Later" moves the session store into core *before* exposing a session API | 0066 §10; plan 39 | Start F with read-only `session/read` on today's store; `session/append` and search after the move. |
| R11 | Eager starts undo part of 0066's first-use start and 0071's fast first draw | 0066 §2; 0071 | Only declared subscribers; after the first draw; four at a time. |
| R12 | Whether a node runs one extension process per session or shares one is unconfirmed | 0066 §1 | `CallAt` on every call makes it explicit; extension state stays scoped by its visibility. |
| R13 | New ask kinds, status segments and keys must be drawn by every client | 0042 (required elements); the UI contract | Conformance fixtures for ratatui, Ink, the ADE and cloud web in the same change; mockups updated. |
| R14 | An interceptor sees every matching tool input and can rewrite results | invariant 1 | The `intercept` aspect, scoped by phase and tool, shown at install. |
| R15 | Rewriting messages in `provider.before` would send what was never recorded | invariant 7 | Expose request options only (B2); message changes belong to the builder (C). |
| R16 | Input an extension sends must not reach clients as the person's message | 0053; 0072 (the AG-UI stream) | `Shown`, and an `Origin` on every message (§K). |
| R17 | Memory written by the model through a tool, where plan 12 allowed writes only from lifecycle handlers (a witness type) | [plan 12](../plans/12-memory.md) "Two doors" | The witness rule stays for interceptors. A tool write is a policy-checked call under `mem.write(<scope>)`, the aspect plan 12 already defines. The decision amends plan 12 to say so. |
| R18 | A role's agent prompt is *added* to the harness's own prompt, so a summariser would carry the whole coding-agent prompt | 0013; [0021](../decisions/0021-the-agents-extension.md) (`RoleAgentDef.prompt`) | For the `summariser` and `compactor` roles, the agent's prompt replaces the base prompt; for every other role it stays added. |
| R19 | Gates in parallel after a chain of rewrites: a gate never sees the original input | the in-process chain's single order | Said in the decision. A gate judges what will actually run, which is the point. The in-process chain keeps its order. |
| R20 | A fallback switches model behind the extension's back: quality and cost change | invariant 2 (every decision audited) | `fell_back` in the reply, a line in the audit, and `Fallback::Fail` for an extension that would rather fail. |
| R21 | `context.compact` as a tool lets a model compact too often | invariant 6 | Counted against the model-call cap; offered only when a compactor exists. |
| R22 | An `Origin` on stored messages: older sessions have none | 0006 (sessions resume) | Absent reads as `person` / `main`; replay is unchanged. |
| R23 | With no limit by default (D1), an extension's timer could keep calling a model while no run is going | invariant 6; 0029 (budgets are opt-in) | Every call audited and counted in the session's cost, shown where cost is shown. `extensions.<id>.maxUsd` caps it. `limits.modelCalls` still bounds calls per turn. |

## Open questions for the user

Every question asked so far is answered (see "Answers so far"). What remains are values and
details a decision can settle as it is written, each with the default it would take:

| # | Question | Default proposed here |
|---|---|---|
| E1 | The cap values: runs an extension starts, hold duration | 3 runs with no person's input between; holds at most 10 min |
| B5 | `RequestOptions`' exact fields, with the provider layer | output ceiling, effort, cache hints, attachments to leave out |
| — | The deadlines and other caps in §Caps | as proposed there |

## Decisions to write, in order

1. **context-api.json is the whole API** (J), so nothing that follows can drift.
2. **Calls say where they run; the bus grows; declared subscribers start with the session** (A).
3. **Model calls through the host** (D), with `config.get` and the TS spawn and join.
4. **Who produced a message** (K) — before E, so input an extension sends is drawn right from the
   start.
5. **Extension input and the driver, timers and holds over the wire** (E), with the caps.
6. **Sessions through the host** (F), read-only first.
7. **Context and compaction: core defaults, named overrides; memory as a contract and tools** (C).
8. **Interceptors from a process** (B), with their composition rules and caps.
9. **Tool selection** (G).
10. **Asking and telling the person** (H).
11. **The MCP connector** (I), its default in process.

Each one names what it amends:
- 0066: what crosses the wire;
- 0067: more hook kinds;
- 0006: `context.edit`, `ext.message` built, `Origin`;
- 0014 §5: bus kinds;
- 0013 and 0021: a summariser's prompt replaces the base prompt;
- plan 12: memory as tools, writes under `mem.write`;
- translation #8: a default compactor and the `context.compact` tool;
- 0072: `SUBAGENT_*`;
- the manifest's singleton rule (R3).
