# Orrery — vision, invariants, decisions

**Read this first.** It says what Orrery is for, what must never break, and
where every decision since the spec is recorded. [`architecture.md`](architecture.md)
is the original specification; where a decision below amends it, the decision
wins.

---

## 1 · Target

**Orrery is a harness creator.** Not one more opinionated coding agent: the
thing you build *your* agent harness with — and then run it.

- **Fully customizable, at every level.** Providers, tools, context, memory,
  permissions, commands, UI, orchestration — and **the flow of the loop
  itself**. One user's harness may plan, then act, then verify; another's may
  never call a tool. Both are Orrery harnesses.
- **A harness a user creates is first-class in the `orrery` CLI.** It is
  installed, selected and run the same way the built-in one is. The built-in
  harness is just the default one, built with the same parts anyone else gets —
  if ours has a shortcut, the shortcut is the bug
  ([`plans/19`](plans/19-extension-seams.md) "The rule").
- **Freedom inside a boundary.** What a harness does is the user's; what it may
  *touch* is decided by the kernel's policy engine, for every harness alike
  (§4 below). Customizable is not the same as unsafe.

Recorded as [decision 0001](decisions/0001-harness-creator-target.md). It
supersedes the line in `architecture.md` §4.6 and §7 that the loop's shape is
fixed.

## 2 · Every level, and where it stands

"Today" is what the spec and the code let a user change now (from
`architecture.md` §7 unless noted). "Target" is what decision 0001 asks for.

| Level | Customizable today | Target |
| --- | --- | --- |
| **Loop / flow** | **Fixed.** The shape (`turn.start` → `context.build` → provider → tools → `turn.end`) is the kernel's; the user sets caps, budgets and what runs at each phase (§4.6) | **User-definable.** A run with an inbox and an agent tree in core; the loop driver, routers and orchestrators are extensions ([decisions 0008](decisions/0008-run-and-agents.md), [0009](decisions/0009-core-owns-the-boundary.md); [`plans/27`](plans/27-runs-agents-extensions.md)), and a process extension sends input, drives and holds a run over the wire ([decision 0078](decisions/0078-extensions-drive-the-run.md)) |
| Providers | Any, as an extension, one per vendor on its native wire; named instances with a `kind`; each declares its own setup steps ([`plans/03`](plans/03-provider-layer.md), [`plans/23`](plans/23-provider-setup.md), [decision 0003](decisions/0003-config-is-the-setup.md)) | Same |
| Tools | Which exist, aliases, visible set per agent ([`plans/04`](plans/04-tool-registry.md)) | Same, and how the visible set is offered: hidden per session, declared or searchable through a selector ([decision 0082](decisions/0082-which-tools-the-model-is-offered.md)); MCP's connector replaceable ([decision 0084](decisions/0084-mcp-a-replaceable-connector.md)) |
| Context · memory | The whole memory provider, interceptors at `context.build`, compaction strategy ([`plans/12`](plans/12-memory.md)) | Same, and context assembly as a stage of a user's flow. **Context builder, context sections, compactor and memory each have a core default and an override named in config; memory is core's `memory.*` tools; a compaction is a checkpoint** ([decision 0080](decisions/0080-context-compaction-and-memory-defaults-and-overrides.md)) |
| Permissions | Grants, consent mode, scope — under the managed clamp ([`plans/07`](plans/07-policy-broker-audit.md)) | Same: this is the boundary every harness sits behind |
| Commands · host flows | Slash commands through a `Command` registry ([`plans/21`](plans/21-onboarding-and-model-switching.md)) | Contributed by a harness or an extension |
| UI | **The host declares the whole UI** as one node tree over AG-UI — layout, banner, thread, overlay, dock, input, footer — and every client draws it with the design's elements, cell for cell ([decisions 0002](decisions/0002-declarative-ui-tree.md), [0007](decisions/0007-design-elements-are-the-contract.md); [`plans/22`](plans/22-declarative-ui-tree.md), [`plans/26`](plans/26-design-elements.md)). **Which client runs is yours:** a client is an extension (`[[provides.clients]]` in an `orrery.toml`; ratatui is one, installed by default, Ink another, a third party's a third), chosen by `--ui` → `[ui] default` → the first installed of the fitting role; json is the kernel's machine output and needs none. **Every Tier 1 element is required of a client** — one that lacks any is refused at install and at attach, with an error naming it; a client's own fixtures are run at install; an HTTP client declares what it draws at attach; only a client holding the `consent` grant may answer an ask ([decisions 0037–0041](decisions/0037-a-client-is-an-extension.md); [`plans/36`](plans/36-clients-are-extensions.md), [`plans/37`](plans/37-consent-flow.md); worked example `extensions/examples/node-client`) | Same, and a harness adds its own elements under the same contract. Extensions ask and tell the person through host-drawn elements ([decision 0083](decisions/0083-asking-and-telling-the-person.md)); every message says who produced it ([decision 0076](decisions/0076-every-message-says-who-produced-it.md)). **The person, an extension and the agent place surfaces** in the thread, a pane beside it, the band above the input or the status line, through one checked call (`ui.show`), each labelled with who placed it; the chrome is configurable, and `input`, `consent` and `trust` stay the host's alone. One client draws the screen and an extension never draws; a Tier 2 element a client lacks shows its sender's fallback, then a text form the same everywhere; `chart`, `raster` and `image` are core kinds; extensions that show UI can stay resident (decisions [0085](decisions/0085-the-client-draws-extensions-place.md)–[0090](decisions/0090-chart-raster-and-image.md); [`plans/41`](plans/41-open-ui.md), built except the ADE). **Every UI change starts from the ground rules** ([decision 0091](decisions/0091-ui-ground-rules.md)): the TUI first, one renderer per screen, the document is the only contract. **An extension shows something new by composing, never by drawing:** a structure of catalog components (`orrery/1`) bound to its data by JSON Pointer, declared in a TOML file with no process or from code; the data travels as AG-UI shared state and the client binds it. A component type the catalog lacks lives in a person's own client, built from our ratatui or Ink library (decisions [0092](decisions/0092-components-are-structures-bound-to-data.md)–[0094](decisions/0094-the-catalog-orrery-1.md); [`plans/42`](plans/42-components-and-the-catalog.md), in progress) |
| Extensions | Which load, in which language, at which scope ([`plans/06`](plans/06-extension-host.md), [`plans/20`](plans/20-every-kind-on-the-wire.md)); one package can ship tools, commands, a **client** and **elements** together, installed, pinned, granted and contained like any other ([`plans/36`](plans/36-clients-are-extensions.md)) | A harness is itself something you install; declared in one line, it registers what it offers at runtime — tools, commands, actions, state ([decision 0010](decisions/0010-extensions-register-at-runtime.md)). **Every extension, ours included, runs in its own process.** Core's supervisor starts it on first use and parks it when idle, and `orrery ext list` / `ps` shows its memory ([decision 0066](decisions/0066-every-extension-is-a-process.md), [`plans/39`](plans/39-every-extension-a-process.md)). **Through the host it reaches the run, models, the session and five kernel phases, under the same calls in every runtime and limits in config** (decisions [0073](decisions/0073-the-context-api-lists-every-call.md)–[0084](decisions/0084-mcp-a-replaceable-connector.md)) |
| Config · profiles | Everything above the managed layer; a profile is a named bundle ([`plans/10`](plans/10-config-layers.md)) | A profile can name the harness (flow) it runs |
| Orchestration | Sub-agents, workflow steps, join and gate strategy ([`plans/11`](plans/11-router-roles-orchestrator.md)) | **An extension**, ours or the user's, on core's run and agent APIs; core keeps the tree, its limits and its log ([decisions 0009](decisions/0009-core-owns-the-boundary.md), [0011](decisions/0011-agent-tree-bounded-and-resumable.md)) |
| Evals | Suites, cases, graders, the run matrix ([`plans/16`](plans/16-eval-runner.md)) | Harnesses compared against each other on the same suite |

## 3 · Principles

1. **Composable over opinionated.** We ship parts and a default assembly, never
   the only assembly.
2. **Core names capabilities, never implementations.** First-party and
   third-party reach the kernel by the same path.
3. **Mechanism, not taxonomy.** Where core would enumerate the kinds a thing may
   be, give the API for what matters and let the extension declare the rest
   ([`plans/19`](plans/19-extension-seams.md) "Corollary").
4. **Host flows are renderer-agnostic.** A flow is surfaces and intents; every
   client gets it for free ([`plans/21`](plans/21-onboarding-and-model-switching.md)).
5. **Everything is observable.** What loaded, what was decided and why, what the
   model saw — recorded, never inferred.
6. **UX and DX are assessed before anything new.** The UI is abstract; the
   experience is not optional. Every feature states its UX check (first frame,
   keys, loading, failure, empty, narrow, no colour, flicker) and its DX check
   (discoverable, obvious names, loud mistakes, an example and a fixture)
   before it is built — the rules are in the root `CLAUDE.md`.
7. **Configuration is the setup.** Whatever a command, a flow or the UI
   configures is a `config.toml` key, and editing it by hand does the same
   thing; neither route can do what the other cannot
   ([decision 0003](decisions/0003-config-is-the-setup.md)).

## 4 · Invariants

What stays fixed **for every harness, including one a user creates**. Each was
decided where it is cited; it is not re-argued here. Changing one needs a
decision that says so (see the rules in [`decisions/`](decisions/README.md)).

1. **The capability rule.** "An extension has no capability except through a
   token the policy engine issued for that specific call."
   (`architecture.md` §3, "The structural rule"; `plans/00-overview.md`)
2. **The communication rules.** Clients send intents, never state mutations;
   the kernel pushes events and clients render, not interpret; every tool call
   is checked by the policy engine before dispatch, no exceptions; the broker
   refuses any call without a live token; extensions never hold an fd, socket
   or secret; every decision is audited, allowed or denied.
   (`architecture.md` §3, "Communication rules — these are the invariants")
   *Clarified by [decision 0037](decisions/0037-a-client-is-an-extension.md) §7:
   the terminal a `tty` grant hands a client is its own display, not a
   capability over the workspace.*
3. **Replaceable means declared.** "If a subsystem can be replaced, it is a
   field here; if it is not a field here, it is ours." (`architecture.md` §4.7)
4. **Core may name a capability, not an implementation** — enforced by the
   `no_vendor_names` test. (`plans/19-extension-seams.md`, "The rule")
5. **Dependency direction.** No `core/` crate depends on an `extensions/`
   crate, except `orrery-harness`, the composition root — enforced by
   `cargo xtask deps-check`. (`harness/README.md`, Build)
   *Amended by [decision 0066](decisions/0066-every-extension-is-a-process.md): once
   [plan 39](plans/39-every-extension-a-process.md) is done, the composition root links no
   extension but the session store.*
6. **Every loop terminates.** Every loop declares a termination predicate.
   Every **sub-agent** and every user-defined flow has a hard cap the kernel
   enforces rather than trusting to the model. The **main agent** is bounded
   by the person (Esc), the provider's limits, or a configured budget; it has
   no cap by default. (`architecture.md` §4.6, §4.10; amended by
   [decision 0029](decisions/0029-budgets-main-free-children-capped.md))
7. **Memory.** Read down your own chain, never across siblings, never write to
   a scope wider than the one you run in; recalled content is recorded in the
   turn as resolved content, never a pointer. (`architecture.md` §4.3, "Two
   rules that are not negotiable")
8. **Roles.** A role binding is intersected with the step's grant and never
   widens it; exactly one binding wins per role per step, and the audit
   records which; phases fire inside every step; an unbound role fails at
   `session.start`. (`architecture.md` §4.6, "Four invariants")
9. **Rendering never applies backpressure** to the agent loop; a stalled client
   degrades its own view, not the run. (`architecture.md` §5.4)
10. **The extension API is stable by rule.** `orrery-ext/<major>` is bumped if
    and only if a valid manifest stops being valid or changes meaning; additions
    ride on `#[non_exhaustive]` types. (`plans/06-extension-host.md`, open
    question 3, "Decided")
11. **Denial is a value.** Denial, budget stop and cancellation are values, not
    errors; per-crate `thiserror` enums with a stable `code`, no `anyhow` in a
    library crate. (`plans/00-overview.md`, "Errors — denial is a value")
12. **Chrome is the host's.** Tier 1 UI nodes — layout, banner, thread,
    overlay, dock, input, footer, status, and the Tier 1 elements (consent,
    trust, toast, retry, update, exit, notify, mode) — are declared only by
    the host. The person, an extension or the agent may configure them and
    place Tier 2 surfaces in the host's placements, each labelled with who
    placed it; `input`, `consent` and `trust` take nothing from anyone else,
    so nothing reads keystrokes meant for the prompt or fakes a permission
    prompt. (decisions [0002](decisions/0002-declarative-ui-tree.md),
    [0007](decisions/0007-design-elements-are-the-contract.md); amended by
    [0087](decisions/0087-placements-panes-and-the-band.md)) *Clarified by
    [0037](decisions/0037-a-client-is-an-extension.md) §7: a client draws the
    chrome; only an extension that is not a client is limited to Tier 2.*
13. **Core owns agent lineage and coordination.** Whoever spawns an agent,
    core records its creator, and the child's grant, limits and budget are
    each a subset of its creator's; cancelling an agent cancels everything it
    created; every message, wait and lock between agents passes through core,
    which enforces policy, logs it and breaks deadlocks. How agents are
    arranged is an extension's.
    ([decisions 0009](decisions/0009-core-owns-the-boundary.md),
    [0014](decisions/0014-core-mechanisms-extensions-shapes.md))

## 5 · Decisions

Every settled discussion is a numbered record in [`decisions/`](decisions/README.md).

| # | Decision | Status | Amends |
| --- | --- | --- | --- |
| [0001](decisions/0001-harness-creator-target.md) | Orrery is a harness creator; the loop's flow is user-definable | accepted · 2026-09-23 | `architecture.md` §1, §4.6, §7 |
| [0002](decisions/0002-declarative-ui-tree.md) | The UI is a declarative tree the host owns; two tiers; fullscreen first | accepted · 2026-09-24 | `architecture.md` §6.2, §6.4, §6.7; `plans/09`, `plans/09b` |
| [0003](decisions/0003-config-is-the-setup.md) | Configuration is the setup; keys in config (literal or `$VAR`); named provider instances; providers declare their setup; `/providers` replaces `/login` | accepted · 2026-09-24 | `plans/21`, `plans/03` |
| [0004](decisions/0004-prompt-dock-and-caret.md) | Prompts dock above the input; the input has a caret, a label and a hint | accepted · 2026-09-24 | decision 0002 |
| [0005](decisions/0005-reasoning-folded-and-instant-stop.md) | Reasoning is streamed and folded by default; Esc and Ctrl+D stop at once | accepted · 2026-09-24 | decision 0002; `orrery-agui` drift list |
| [0006](decisions/0006-session-event-thread.md) | A session is an append-only event thread; everything else is a projection; sessions resume, list and search | proposed · 2026-09-24 | `plans/02`, `plans/25` |
| [0007](decisions/0007-design-elements-are-the-contract.md) | The design's elements are the UI contract, cell for cell; one drawing per language; `Element` and `Overlay` nodes | accepted · 2026-09-25 | decisions 0002, 0004, 0005 |
| [0008](decisions/0008-run-and-agents.md) | A run is the task; agents work inside it and talk through core — availability, locks, message modes, routers, internal agent tools; data decides | accepted · 2026-09-26 | decision 0001 (Q1), `architecture.md` §4.6, `plans/05` |
| [0009](decisions/0009-core-owns-the-boundary.md) | Core owns the boundary; everything else is an extension, sub-agents included; invariant 13 | accepted · 2026-09-26 | `architecture.md` §4.7, §4.10; `plans/11`; §2, §4 |
| [0010](decisions/0010-extensions-register-at-runtime.md) | Declaring an extension is one line; it registers tools, commands, actions and state at runtime; a config value is a cap | accepted · 2026-09-26 | `plans/06`, `plans/19`, `plans/21`; decision 0003 |
| [0011](decisions/0011-agent-tree-bounded-and-resumable.md) | The agent tree is bounded, costs nothing while it waits, and resumes whole | accepted · 2026-09-26 | decision 0006, `plans/25` |
| [0012](decisions/0012-open-questions-as-built.md) | The open questions of 0008–0011 as plan 27 built them: permissions decided by an extension and enforced by core, the driver's contract, automatic resume, default limits | proposed · 2026-09-26 | the open questions of 0008–0011 |
| [0013](decisions/0013-agent-personas-from-files.md) | Agent personas are Markdown files (`.orrery/agents/*.md`) read by the `agent-personas` extension and registered as agent definitions; a spawn can name one; tool allowlists such as `bash(readonly)` are narrowing policies | accepted · 2026-09-26 | decision 0010 §2, `plans/10`, `plans/27` |
| [0014](decisions/0014-core-mechanisms-extensions-shapes.md) | Core gives the mechanisms of multi-agent work (lineage, ceilings, lifecycle, messaging, coordination, a deadlock watchdog, events); extensions give its shape. Core's agent tools cannot be replaced, built-ins can be shadowed; resume is an extension interface | accepted · 2026-09-26 | invariant 13, decisions 0008 §4, 0011 §2/§4, 0012 |
| [0015](decisions/0015-watching-extension-state.md) | Extensions watch one key of another extension (`ctx.watch`); clients watch public extension state mirrored into the UI document (`ext.<id>.<key>`); the theme extension's `/theme [toggle]`; a client's own command yields to the host's | accepted · 2026-09-26 | decision 0010 §3 |
| [0016](decisions/0016-one-context-api-every-runtime.md) | One context API in every runtime (`protocol/context-api.json`, a conformance test per binding): `state.get/set/watch/unwatch`; `watch` returns its unsubscribe; RPC `state/watch`, control-wire `state.watch`; clients watch instead of a document copy | accepted · 2026-09-26 | decision 0015 §2 |
| [0017](decisions/0017-light-and-dark-palettes.md) | The theme extension's `light` / `dark` are the design's paper / graphite palettes and pixel frames; mono and ansi-16 are never overridden; `ORRERY_THEME` wins over the extension's first value only | accepted · 2026-09-26 | decisions 0007, 0015 |
| [0018](decisions/0018-steady-caret.md) | The caret is steady in every client, not blinking | accepted · 2026-09-26 | decision 0004 §3 |
| [0019](decisions/0019-real-cost-and-resume-on-exit.md) | Each provider declares what its models cost (source and date), `[prices]` overrides, unknown is `—`; cost shown everywhere; every exit names the session and `orrery --resume <id>` | accepted · 2026-09-26 | `plans/10`, `plans/03`, exit summary L2·35 |
| [0020](decisions/0020-everything-is-a-tool.md) | Everything an extension offers to be called is a tool; a tool may carry a command; actions are retired; every caller goes through the same tool checks; every tool visible to the model until context building is decided | accepted · 2026-09-27 | decisions 0008 §4, 0010 §2/§4/q4, 0015 §3 |
| [0021](decisions/0021-the-agents-extension.md) | Core runs an agent (attached, context enum, fresh by default; its instructions are its system prompt, no "persona" concept); the `agents` extension manages agent files, one command per agent, `/agents`, `/agents create`, and the spawn tool | accepted · 2026-09-27 | decision 0013 §2/§3, `plans/28` |
| [0022](decisions/0022-agents-as-built.md) | Plan 31 as built: a fresh spawn runs on an empty branch (`SessionStore::fresh_branch`), `fork` is built, an attached spawn from the main thread opens a run when none is going, a bare command asks its tool's fields in the dock, a tool may return a surface (`$surface`) | settled by 0025 · 2026-09-27 | decision 0021 §2, plan 30's command runner |
| [0023](decisions/0023-an-agent-creates-agents.md) | `/agents create <text>` runs a built-in agent-creator (tailored system prompt, infers fields, asks only what it must, writes a full agent file); `agents.create` with explicit fields stays; `/agent` alias | accepted · 2026-09-27 | decision 0021 §3, `plans/31` step 6 |
| [0024](decisions/0024-tool-calls-are-folded-lines.md) | Every tool call (main agent and sub-agents) is one folded line — state, name, main argument; output opens by click or Ctrl+O, which acts on the last expandable item | accepted · 2026-09-27 | decision 0005, the tool-call element |
| [0025](decisions/0025-agents-as-built-settled.md) | 0022 settled: fresh/fork, attached run, surface and command choices accepted; a surface carries an id and a later publish replaces it in place; the bare-command dock form is dropped | accepted · 2026-09-27 | decision 0022 |
| [0026](decisions/0026-context-creator-brief.md) | A sub-agent starts from a brief: the creating extension supplies a brief prompt, core runs it on the producer's conversation, the child starts fresh with the brief (`Summary`, now built); permissions only narrow | accepted · 2026-09-27 | decisions 0021 §2/q1, 0022 §1/q1 |
| [0027](decisions/0027-attached-and-background-tasks.md) | Attached tasks (inline in the thread, the main thread waits, Esc cancels) vs background tasks (sub-agents, processes; status-line count and `/tasks` with ✕); sub-agents die with their producer, marked not erased; processes live until asked; the subagents panel goes | accepted · 2026-09-27 | decisions 0008, 0021 q2, 0022 §2/q2; L2·14 |
| [0028](decisions/0028-quit-is-not-cancel.md) | Quitting records `closed`, not `cancelled`, and resume continues it; every run (attached tasks too) is recorded; `--continue` skips empty sessions | accepted · 2026-09-27 | decisions 0005 §4, 0011 §3–4; plan 25 |
| [0029](decisions/0029-budgets-main-free-children-capped.md) | Main has no budget by default (config `[budget]` or `--max-turns` / `--budget <usd>`); a sub-agent is always capped, 16 turns by default, set by the spawn, the brief, the extension or core; core appends an exit condition to every sub-agent; provider limits retry then stop | accepted · 2026-09-28 | invariant 6, decisions 0011 §1, 0026 §1 |
| [0030](decisions/0030-agents-always-report.md) | Every agent API ends in an outcome the producer gets in the waiting call; `wait_for` returns reports (budget stops say what was found); `agent_inspect`; a 5-minute check-in while waiting | accepted · 2026-09-28 | decisions 0011 §2, 0014 §3 |
| [0031](decisions/0031-task-indicator-and-agent-views.md) | Footer indicator `2 agents · 1 background task`, reached by ↓ from the input; Enter opens the list; Enter on an agent switches to its own thread view; a view switcher `main · a · b`; typing in an agent's view steers it; a process's view is its log | accepted · 2026-09-28 | decisions 0027 §1/§5, 0024 q1 |
| [0032](decisions/0032-sub-agents-fire-and-forget.md) | Sub-agents are fire-and-forget: a report starts a new turn of an idle producer or joins a busy one; `wait_for` is optional; extensions reach children through the context; a tool call waits 300 s by default; the brief never invents a budget; reports carry last tool outputs and still-running processes | accepted · 2026-09-28 | decisions 0029 §2, 0030 §3; the kernel's tool budget |
| [0033](decisions/0033-view-switcher-states.md) | The view switcher holds main, running agents and the open view; a finished agent is green or red while open and leaves when the person does; the cursor is hidden while a frame is drawn | accepted · 2026-09-28 | decisions 0031 §4, 0018 |
| [0034](decisions/0034-briefs-never-block-a-spawn.md) | A spawn returns at once and briefs are written in the background, in parallel; an empty or failed brief is retried once, then the agent starts on its plain task; briefs read the producer's conversation; a partial spawn is `ok`; `wait_for` described as the model's explicit choice | accepted · 2026-09-28 | decision 0026 §1, 0032 §1; plan 32 part B |
| [0035](decisions/0035-briefs-as-built.md) | A brief is paid from the new agent's own share; the brief is its own session entry (`agent.briefed`); the producer's conversation did reach the brief (0034's premise corrected) | accepted · 2026-09-30 | decisions 0034, 0026; plan 32 B2 |
| [0036](decisions/0036-quit-with-main-idle-closes-the-tree.md) | A quit with main idle closes the tree (a second `closed` stop of main's last run); a log ending with a `completed` run's agents working was cut off by a crash; both are continued with main idle, and main is woken with what was not restarted | proposed · 2026-09-30 | decision 0028 §1 |
| [0037](decisions/0037-a-client-is-an-extension.md) | A client is a contribution of an extension (`provides.clients`), installed, pinned, granted and contained like any; ratatui, json and Ink become packages; a client needs a grant (`draw`, `consent`, `tty`); `[ui.<id>]` retired; invariants 2 and 12 clarified | accepted · 2026-09-30 | decision 0016, plan 19 §C, invariants 2 and 12 |
| [0038](decisions/0038-the-client-role-on-the-wire.md) | The client role uses the extension host's JSON-RPC framing with method set `orrery-client/1`; the payload stays AG-UI; the terminal is inherited and the channel is `ORRERY_ENDPOINT` | accepted · 2026-09-30 | decision 0016, plan 08 |
| [0039](decisions/0039-extensions-provide-elements.md) | Extensions provide elements (`provides.elements`, props, fixture, fallback); a client declares what it draws at attach; chrome stays the host's | accepted · 2026-09-30 | decision 0007, `architecture.md` §6.3 |
| [0040](decisions/0040-choosing-a-client-and-what-it-must-draw.md) | ratatui is the default client, installed as an extension; `--ui` → `[ui] default` → first installed client of the fitting role, by id → error; json is the kernel's machine output, not a client; elements required to run vs required for a capability (safe default + warning); first-party clients draw everything | accepted · 2026-09-30 | decisions 0002 §2/§5, 0037 §3, 0039 §5; project `CLAUDE.md` |
| [0041](decisions/0041-consent-as-built-and-who-answers.md) | Consent is specified but not built (every ask folds to deny, `--consent` unread); build it as specified; a client answers only if it draws `consent` and holds the grant; nobody able → denied at once, naming why; attach never refuses | accepted · 2026-09-30 | decision 0037 §5; `architecture.md` §4.8, §5.2 |
| [0042](decisions/0042-required-elements-no-fallback.md) | Every Tier 1 node and element (consent included) is required; a client missing one is refused at install, registration and attach, naming what to implement; no element fallbacks; the only fallback is choosing a client | accepted · 2026-09-30 | decisions 0040 §4–5, 0039 §2/§5, 0041 §3 |
| [0043](decisions/0043-animations-on-the-wire.md) | An animation (the mark) is a definition the host sends over AG-UI (`orrery.ui.anim`) at attach, never on json output; one component per language (`orrery-anim`, `@getorrery/anim`) draws any definition as an inline image (Kitty, iTerm2, Sixel), pixel frames or glyphs; only the host's own definitions for now; generated from the design | accepted · 2026-10-10 | decision 0007 §2, §6 |
| [0044](decisions/0044-node.md) | `serve` becomes `orrery node`: one long-running kernel per machine (`node up/down/status/token`), many sessions (`Hello.session`, `new`, `sessions.list`), an Ed25519 key and issued tokens (loopback needs none), pipe clients answer consent, late-join snapshot to the joiner only with store fallback, lease endpoint, interactive `attach [machine/]session` | accepted · 2026-10-12 | `plans/08` open question 1, `plans/17` task 4, decision 0041 §2 |
| [0045](decisions/0045-relay-and-the-ws-wire.md) | The node's `/ws` listener speaks the pipe's protocol one frame per message; every request on a pipe or WebSocket gets a `{t:"reply"}`; `orrery-relay` joins clients to sessions over one outbound socket per node (node token + signed challenge, client token by account, `Hello.token` stripped, nothing else carried); `node join`, `login`, `machines`, `sessions`, `attach <machine>/<session>`; cloud config merged into the user layer, hand keys kept | accepted · 2026-10-13 | `plans/08`, decision 0044 §7 |
| [0046](decisions/0046-sessions-in-containers-changes-git-permissions.md) | `[node] sessions = "container"`: a session is `orrery serve` in its own container, set up from the repo (self-heal brief on a failed first setup), bridged to the node's hub, hibernated when idle; `sessions.new {repo, branch, agent, prompt}` / `sessions.end` on every control path (worktree on a host node, clone in a container); `orrery.session.changes` on the wire for drawing clients, never on json; `git.commit`/`push`/`pr` tools gated by allow/ask/deny with an ask floor for unnamed verbs; heartbeat with real state and the extension inventory; `join --env-file` also starts the node | accepted · 2026-10-13 | decisions 0044, 0045, 0041, 0043 §2; platform decisions 0006, 0008 §4 |
| [0047](decisions/0047-the-platform-run-end-to-end.md) | The platform run end to end: a node holds consent with nobody attached (needs-you push); unknown session ids refused; `HelloAck.machine`; heartbeat on change + `/node/notify`; `restart` implemented; container setup history kept and replayed; `changes.pushed`; client token checked before the relay upgrade; 60 s relay tickets; per-action `[permissions] shell/network/commit/push/pr` keys; `--version --json`, `node status` exit 1 | accepted · 2026-10-13 | decisions 0041 §3, 0044, 0045, 0046 |
| [0048](decisions/0048-host-sessions-survive-a-node-restart.md) | A host session survives `node down`, an upgrade or a crash: the node writes its host sessions to `~/.orrery/node/host-sessions.json` on every start, end, run and wake; a restart lists them `hibernated` (sessions.list, heartbeat, cloud); the first attach or message resumes from the store with the transcript replayed; `retain_days` sweeps them | accepted · 2026-10-13 | decisions 0044, 0046 §8, 0028; platform decision 0009 §3 |
| [0049](decisions/0049-reasoning-is-one-key.md) | Reasoning is one provider key, `[providers.<name>] reasoning = "off" · "low" · "medium" · "high"`; core names the capability (`ProviderSettings::reasoning`), each provider maps it to its parameter and declares it; `thinking`/`effort`/`think` stay as aliases (`reasoning` wins); kinds with none ignore it and say so | accepted · 2026-10-14 | `plans/23` §2b |
| [0050](decisions/0050-attachments-are-agui-content-parts.md) | Attachments are AG-UI 1.0 `ContentPart`s on the wire (`UserInput.parts`, `/run` content arrays); the kernel resolves them (text inline, images where the provider reads them, the rest refused); inline data only; 5 MB a file, 10 MB a message; `run --attach` | accepted · 2026-10-14 | `plans/08` open question 4, `plans/01` |
| [0051](decisions/0051-the-persons-workspace-actions.md) | The person's own `workspace.read` / `workspace.commit` / `workspace.push` on a session's workspace are node-level requests on every control path (not tools: no token, no consent; audited `person.action`); errors carry a stable `code` (reply field, `x-orrery-code` over HTTP); the work is `orrery-ext-git`'s library half reached through `orrery-harness`; `session.worktree = false` works in the repository in place | accepted · 2026-10-14 | decisions 0046 §2/§7, 0045 §2; platform decision 0011 |
| [0052](decisions/0052-delivered-config-reaches-new-sessions.md) | Configuration delivered to a running node (or written by hand) reaches its next new session: rules, provider, model and kernel limits are read from the layers per new session, no restart; `--provider` still wins; a running session keeps its provider (`/model` moves it) | accepted · 2026-10-16 | decision 0045 §7; platform decision 0007 |
| [0053](decisions/0053-the-persons-message-is-on-the-stream.md) | Every prompt or steer a client sends is on the session's stream as `CUSTOM orrery.user.message` (`{ id, role: "user", content, run_id, attachments, steer }`), before its run; a node's history and resume replay it once per stored prompt; attachments named, not sent; the sender draws it once; `run -p` unchanged | accepted · 2026-10-16 | decisions 0045, 0050; platform decision 0001 |
| [0054](decisions/0054-a-node-says-what-it-overrides.md) | A node names, on its heartbeat, the delivered keys its own user layer keeps over the cloud's (names only), logs it once per change, and Cloud web says it where the key is set; a hand edit of the user layer fetches `/node/config` at once (2 s look); a session on a repository names the repository and its branch in its banner | accepted · 2026-10-16 | decisions 0045 §6, 0046 §8; platform decision 0007 §4 |
| [0055](decisions/0055-a-write-journal-tells-a-flow-from-a-hand-edit.md) | A tagged write (`UserConfig::tagged`, the setup flows say `flow`) is noted in `config-writes.json` only where that journal exists (a joined node creates it); a node records each delivered key's value hash, reports local changes (added / changed / removed, secrets masked, origin flow or hand) on its heartbeat, keeps them until answered, and acts on `answers` (upload over the control plane, or take Cloud's); standalone unchanged | accepted · 2026-10-16 | decisions 0003, 0054 §1; platform decision 0012 |
| [0056](decisions/0056-workspace-read-reads-the-base.md) | `workspace.read` takes `base: true`: the file as git's index holds it (`not_found` when new), so a client far from the disk draws a changed file's diff | accepted · 2026-10-16 | decision 0051 |
| [0057](decisions/0057-workspace-read-says-its-side.md) | The reply to `workspace.read` says `base: true` for the index side; a node that leaves it out is too old, and the client says so rather than diffing the disk against itself | accepted · 2026-10-17 | decision 0056 |
| [0058](decisions/0058-requests-carry-who-sent-them.md) | Every request carries its sender (`ConnId`, client, draws, grants, relayed user); `consent.answer` is checked against the element and grant (`consent_not_granted`); a flow's surface carries `requester` and refuses other senders (`not_requester`), the others draw it read-only | accepted · 2026-10-17 | decisions 0045 §5, 0046 §3, 0041 §2; platform 0016 |
| [0059](decisions/0059-cloud-is-a-cli-feature.md) | Cloud mode (join, relay link, config sync, session replication, handoff) is `orrery-cli`'s `cloud` feature; shipped builds carry it, being joined turns it on; an extension stays the target once the seams exist | accepted · 2026-10-17 | decision 0045 §6; platform 0013 |
| [0060](decisions/0060-profiles-carry-env.md) | `[profile.<name>]` gains `env` (references; process env wins); MCP servers are named in `extensions`; `default` is the empty profile; `/profile` and `orrery profile list\|show`; a live change applies at the next turn through the disposer | accepted · 2026-10-17 | `orrery-config` profile; platform 0017 |
| [0061](decisions/0061-profiles-default-picks-the-profile.md) | `[profiles] default = "<name>"` picks the profile without `--profile` (`--profile` → it → `default`); `/profile use` writes it; a node session's named profile wins | accepted · 2026-10-18 | decision 0060 §3–§4 |
| [0062](decisions/0062-pooled-relays.md) | Pooled relays: presence names the replica holding each machine (latest online wins); a client is admitted where it lands and carried to the holder over a signed `/internal/client/…`; hints and revokes go to the holder | accepted · 2026-10-18 | decision 0045 §3–§4 |
| [0063](decisions/0063-the-node-runs-sessions-through-the-runner.md) | `node.sessions = "container" \| "k8s"` both run through `SessionRunner`, never a host fallback (`k8s`: the `k8s` feature); a pod holds its workspace and state on its volume and its `serve` watches itself; snapshot past `hibernate_hours`; container sessions move, and `/handoff` in one is the node's | accepted · 2026-10-18 | decision 0046 §1, §3, §6 |
| [0064](decisions/0064-the-bridge-carries-the-outbox-and-the-extensions.md) | A container's `serve` answers `bridge.*` from its node's bridge only: `bridge.outbox` replicates a pod's store turn by turn from its own `sessions.db`, `bridge.extensions` relinks the node's extension cache (Docker gets it too) and rewrites its configuration after an install or a removal | accepted · 2026-10-18 | decision 0063 §2 and open questions; decision 0046 §3 |
| [0065](decisions/0065-extensions-listed-and-verified.md) | Extensions are listed by the npm/crates keyword `orrery-extension` + `orrery.toml` (nightly crawl, unverified, install by source) and verified through the signed public index (`orrery publish` → PR to `kouji-dev/orrery-registry`, re-signed); bare names are verified names; the install fetches the index itself; report and revoke | accepted · 2026-10-19; §1–3, §5 superseded by 0097 for the public index | plan 15; platform 0020 |
| [0066](decisions/0066-every-extension-is-a-process.md) | Every extension, ours included, runs in its own process, reached only through core's supervisor. The supervisor starts it on first use with a timeout, logs crashes then backs off and marks it broken, parks it when idle, and watches a heartbeat. `Launcher` and `Connection` are separate; JSON-RPC over a per-spawn pipe with a token comes first. No inherited environment: config and a data folder arrive at load, and secrets only through the context. Offers are cached at install by exe hash. `orrery ext list`, `ext ps` and `/extensions` show state and memory. The session store stays linked for now | accepted · 2026-10-22 | plans 06, 20, 36; decision 0037 §3; invariant 5 |
| [0067](decisions/0067-policy-and-router-hooks-out-of-process.md) | Answers 0066 open question 3: a hook that can be data is data, evaluated by the host (the command allowlist). Otherwise a process extension's policy or router is asked as `policy/check` / `router/route` through its supervisor with a 5 s deadline; a policy that does not answer, crashed or is broken denies, naming the extension; a router falls back to deliver as asked | accepted provisionally · 2026-10-22 (to confirm with the user) | decisions 0009, 0066; plan 39 P8 |
| [0068](decisions/0068-shipped-extensions-trust-grants-and-off.md) | Shipped extensions (beside the binary) are trusted by location and granted the `net`/`creds` they declare; a setup's configured `baseUrl`, credential and fixture `path` count as granted; a `deny` always wins. `[extensions.<id>] enabled = false` turns any extension off; `orrery remove` writes it for a shipped one | proposed · 2026-10-22; §1 superseded by 0069 | decision 0066 open questions 1–2; plan 39 T4.4, P7 |
| [0069](decisions/0069-extensions-live-in-dot-orrery.md) | Extensions load only from `~/.orrery/extensions` and `<workspace>/.orrery/extensions`, never beside the binary; listings show both with `FROM` and mark a hidden copy `shadowed`. Installers and `dev-extensions` copy ours there; updates are by hand; ours are trusted by id in the user layer only | accepted · 2026-10-23 | decision 0066 open question 2; supersedes 0068 §1; plan 39 T4.2, T4.4, P9 |
| [0070](decisions/0070-each-model-has-its-own-context-window.md) | Each model has its own context window: `[windows."<model>"] tokens` in config, else the window the provider runs it at, else what it lists live (never above what its requests get), else the extension's declared sheet, else `max_context`. The kernel compacts and the footer measures against the same window | accepted · 2026-10-23 | decision 0019; decision 0007 (footer) |
| [0071](decisions/0071-the-tui-opens-before-extensions-are-up.md) | Bare `orrery` starts its client and declares the screen before the session is built; the input says `starting extensions…` and what is sent then waits for the session. Installed extensions start four at a time, admitted in discovery order | accepted · 2026-10-24 | decision 0066 §2, §8; decision 0002 |
| [0072](decisions/0072-stock-ag-ui-clients-work.md) | A stock AG-UI client works unmodified: `POST /run` streams one run (`RUN_STARTED` first, a snapshot, its frames, closed after it ends; `409` while one is in flight); a run ends once (`RUN_ERROR` alone; cancelled is an `outcome`); `STATE_DELTA` is RFC 6902 only (`add` creates, streamed text is `chunks`); `seq`, `merged_from` and `outcome` move to `metadata.orrery`; tested with the stock `HttpAgent` against the real kernel | accepted · 2026-10-25 | plan 08; decision 0038 §2 |
| [0073](decisions/0073-the-context-api-lists-every-call.md) | `context-api.json` lists every call between host and extension — extension, client and host calls — each in the file first, then in the Rust SDK and `@getorrery/ext` with a binding test, a docs page and a fixture; `agents.spawn`, `agents.join` and `person.ask` reach `@getorrery/ext` now | accepted · 2026-10-25 | decision 0016 §1 |
| [0074](decisions/0074-calls-say-where-they-run-and-the-bus-grows.md) | Every host call carries `at {session, branch, turn, agent}`; `session.info`; the bus adds `session`, `turn`, `tool` and `context` kinds (observe-only, `EventKind` non-exhaustive); an extension that declares `subscribes` starts with the session, after the first draw | accepted · 2026-10-25 | decision 0014 §5; decision 0066 §2, §8 |
| [0075](decisions/0075-model-calls-go-through-the-host.md) | `model.complete`: one completion through the host, the key never in the extension; model by reference — the caller's by default, the session's, the extension's own setting, a role's, a named one — with a fallback that says so; `system`, `effort`; charged to the run, else to `maxUsd` (no limit unless set); `config.get` | accepted · 2026-10-25 | decision 0066 open question 1; `judge/complete` |
| [0076](decisions/0076-every-message-says-who-produced-it.md) | Every message says who produced it (`person`, `main`, `agent:<id>`, `ext:<id>` via input, model or agent); an extension's model call or agent is its own segment under the call that caused it, `SUBAGENT_*` on the stream, drawn as a nested block labelled with the extension's id | accepted · 2026-10-25 | decisions 0006 §2, 0053, 0072 |
| [0077](decisions/0077-limits-on-extensions-are-config-keys.md) | Limits on extensions are `config.toml` keys in `[limits]`: runs an extension starts, holds, interceptors per phase and their deadlines, requests in flight, model calls per turn; `extensions.<id>.maxUsd`; every refusal names its key | accepted · 2026-10-25 | decision 0067 open question 1 |
| [0078](decisions/0078-extensions-drive-the-run.md) | An extension sends input like a client (`run.send`: `SendTarget`, `shown` as message, lead or hidden, never as the person's); `run.status`; the driver crosses the wire unchanged (`driver.afterTask`); host-held timers that may hold the run; nothing returns "continue" | accepted · 2026-10-25 | decisions 0067, 0066 |
| [0079](decisions/0079-sessions-through-the-host.md) | `session.read` outside grading (this branch, paged, read-only, from the last compaction) and `session.append` (0006's `ext.message`, under `session.write`); an agent reads only its own chain; search deferred | accepted · 2026-10-25 | decision 0066 §10; plan 39 "Later"; decision 0006 |
| [0080](decisions/0080-context-compaction-and-memory-defaults-and-overrides.md) | Context builder, context sections, compactor and memory: a core default each, an override named in config. Builders return edits by entry id, after the cache breakpoint, recorded. Compaction at overflow and through core's `context.compact {upto, focus, instructions}`; a compaction is a checkpoint that keeps its cost; the default summarises with the `summariser` role, whose prompt replaces the base prompt. Memory is core's `memory.*` tools; none is built now | accepted · 2026-10-25 | plan 12; translation #8; decisions 0013, 0021, 0006; `architecture.md` §4.3 |
| [0081](decisions/0081-interceptors-from-a-process.md) | Interceptors from a process at `tool.before`, `tool.after`, `context.build`, `memory.recall`, `provider.before` (options only): async with a timeout after the sync in-process chain; rewrites chain in layer order and a deny stops them, gates run in parallel after, then policy; gates fail closed, rewrites open; the `intercept` aspect | accepted · 2026-10-25 | decision 0067; translation #1 |
| [0082](decisions/0082-which-tools-the-model-is-offered.md) | An extension hides and shows tools within the visible set, never beyond it; a selector (`[tools] selector`) splits it into declared and searchable; core's `tools.search`; the offer changes at turn boundaries only | accepted · 2026-10-25 | plan 04 |
| [0083](decisions/0083-asking-and-telling-the-person.md) | `person.ask` kinds (choose, confirm, text, form); `ui.notify` and `ui.status`, drawn by the host and labelled; keys as data (`[[provides.keys]]`), Esc, ^C, ^D, Enter and Tab reserved; no custom terminal components | accepted · 2026-10-25 | decision 0023 |
| [0084](decisions/0084-mcp-a-replaceable-connector.md) | Core keeps MCP's ids, grants, policy and audit; the connector is a part, `orrery-mcp` in process by default (`[mcp] connector` overrides); HTTP, SSE, OAuth, prompts as commands, resources; sampling and elicitation through the host; extension-declared servers; deferred servers | accepted · 2026-10-25 | plan 13 |
| [0085](decisions/0085-the-client-draws-extensions-place.md) | The host declares what and where, the client draws how; props are the declarer's and the same in every client; one client draws a screen and an extension is never one; no extension drawing code (`renderers` withdrawn, still accepted and unused); sessions never migrate between clients | accepted · 2026-10-31 | `architecture.md` §6.3; decision 0039 §1–§3 |
| [0086](decisions/0086-tier-2-fallback-then-text.md) | Tier 2: native, then the fallback the sender stored with the node (optional, core elements only), then a text form the same in every client (`key value` beyond the core kinds); the client resolves; the text form serves `run -p`, `--json`, `session/read` and stock AG-UI clients | accepted · 2026-10-31 | `architecture.md` §6.2; decision 0039 §2; decision 0042's open question |
| [0087](decisions/0087-placements-panes-and-the-band.md) | Placements `pane.left`, `pane.right` and `band` beside `inline`, `footer` and `hidden`; panes are regions of `layout` and the band rows of `dock`, so no manifest stops being valid; placed surfaces belong to the session (unsealed) and stack; the chrome is configurable, `input`, `consent` and `trust` the host's alone | accepted · 2026-10-31 | invariant 12; decision 0002 §5; `architecture.md` §6.1, §6.7 |
| [0088](decisions/0088-one-call-places-a-surface.md) | `ui.show` and `ui.hide` for the person (`[ui.placements]`, `/ui` writing config), an extension (`ui/show`, any time after `ext/load`) and the agent (core tools, searchable); `ui(<placement>)` rules; labelled; runtime placements are session content; default placements in the manifest are drawn before extensions are up; view bindings wired | accepted · 2026-10-31 | `ui/surface`; `architecture.md` §6.7; decision 0083 |
| [0089](decisions/0089-extensions-that-show-ui-stay-resident.md) | `resident = true` (manifest, overridden by `[extensions.<id>] resident`) keeps an extension unparked; what an extension placed belongs to the host: kept when it is parked, `stopped` with the fix when it crashes, removed when it is unloaded | accepted · 2026-10-31 | decision 0066 §2 |
| [0090](decisions/0090-chart-raster-and-image.md) | Core kinds `chart` (bars, sparkline, line), `raster` (packed cells, half-blocks in a terminal) and `image` (inline data under decision 0050's limits, `orrery-anim`'s encoders, `alt` elsewhere); readable without colour | accepted · 2026-10-31 | decision 0002 §2 |
| [0091](decisions/0091-ui-ground-rules.md) | UI ground rules every UI change starts from: the TUI first; one renderer per screen; extensions compose catalog components and never draw; two ways to declare (TOML or code); the document is the only contract and each client draws the catalog itself; core means every first-party client (ratatui, Ink, the web shell) draws it; one fallback order; new component types only in a person's own client | accepted · 2026-10-31 | nothing (gathers 0002, 0037–0042, 0085–0090) |
| [0092](decisions/0092-components-are-structures-bound-to-data.md) | A component is a structure of catalog components and its data, bound by JSON Pointer (values, `${…}`, lists, `visible`, comparisons, formats; no code). Declared (`runtime = "none"`, data from a file or host values, declared actions) or from code (`ui.show {component, data}`, `ui.data(id).set/patch`, `ui/event`). AG-UI shared state: `/ui/components`, `/data/<owner>/<id>`, `STATE_DELTA`; the client binds (one Rust, one TS binder); local view state stays in the client; checked with the path; camelCase props | accepted · 2026-10-31 | decision 0088 §6; decision 0002 §2; `architecture.md` §6.1, §6.2 |
| [0093](decisions/0093-your-own-client-from-our-libraries.md) | ratatui and Ink are libraries with a builder: a person's own client draws everything ours does plus their components (by element id), compiled in or bundled, never loaded at runtime, installed like any client; the only way to add a component type, sent with a fallback of catalog components; semver | accepted · 2026-10-31 | nothing (builds on 0037, 0039, 0085) |
| [0094](decisions/0094-the-catalog-orrery-1.md) | The catalog `orrery/1`: 32 component ids (16 extensions have, several widened, `stack` as `row` and `column`; 4 host nodes opened: list, button, command, collapsible; 12 new: box, tabs, divider, heading, link, badge, callout, kv, code, stat, textarea, files); each with a props schema, a text form, 80/40 and no-colour fixtures, keys, drawn by every first-party client; links and file refs open through the host; kept out: Tier 1, placements, what a terminal cannot draw, input capture, file pickers; grows additively by decision | accepted · 2026-10-31 | decision 0002 §2; decision 0090 |
| [0095](decisions/0095-one-binder-in-rust.md) | One binder: `orrery-bind` in Rust, used by the host and ratatui, and compiled to WebAssembly as `@getorrery/bind` for Ink and the web shell; the binding fixtures stay the contract, and a client in another language writes its own binder against them | accepted · 2026-10-31 | decision 0092 §5 |
| [0096](decisions/0096-ink-moves-with-ratatui.md) | Ink stays first-party, held to the whole catalog; ratatui and Ink move together in every change, proven by Ink matching ratatui's snapshots | accepted · 2026-11-01 | decision 0091 open question |
| [0097](decisions/0097-the-index-lives-in-orrery-releases.md) | Orrery's extension list is one unsigned `extensions.json` at the root of `kouji-dev/orrery-releases` `main` (raw URL); an author lists an extension by a pull request adding their entry, CI checks the format; a bare name resolves to the entry's `source` and installs unpinned; `orrery publish` and the Orrery signing key are gone; a signed `[registry] index` + `key` stays for organisations | accepted · 2026-11-01 | decision 0065 §1–3, §5; platform 0027; plan 15 |
| [0098](decisions/0098-install-by-runtime-and-managing-extensions.md) | The manifest runtime decides how an extension installs (compiled: a per-target zip from its GitHub release + checksums; node: clone, lockfile with scripts off, a consented build step; python: pinned requirements); built-ins are published as release zips and listed `builtin`, updating with Orrery; browse, install, load/unload, remove (config kept unless asked) and update are one workflow in the CLI, `/extensions`, the ADE and the chat; the ADE page is Add-ons (extensions + IDE add-ons) | accepted · 2026-11-01 | decisions 0065 §4, 0097 |

## 6 · Open questions

### Q1 · How does the flow become user-definable?

Decision 0001 says *that* the loop's flow is the user's; not *how*.
**Answered** by decisions [0008](decisions/0008-run-and-agents.md) and
[0009](decisions/0009-core-owns-the-boundary.md): core runs a run — inbox,
agent tree, stop rule, budget on every step — and the loop driver, routers and
orchestrators are extensions that drive it by sending input. The driver's exact
contract is settled in [`plans/27`](plans/27-runs-agents-extensions.md) step 2.
The candidates it was weighed against:

- **A declared flow.** The loop's phases become nodes a profile (or a harness
  package) wires into a graph: which stages, in which order, with which exits.
  The kernel runs the graph and enforces invariant 6 on it.
- **A loop provided by an extension.** A `loop` contribution replaces the whole
  pass; the kernel keeps only the boundary — policy, budgets, the session tree.
- **Hooks at every phase.** Keep the kernel's loop and make every transition
  interceptable. Cheapest, and the least free.

What the answer must keep: every invariant in §4; replay and attach from the
session tree; the same AG-UI events, so every client still draws any harness.

### Q2 · What is "a harness", as something you install and select?

A profile, a package, an extension kind, or a mix? (Since [decision 0037](decisions/0037-a-client-is-an-extension.md), a package can also ship the clients a harness draws with.) How `orrery` lists them,
picks one (`--harness`, `[harness]`, `/harness`), and what the built-in one is
made of.
