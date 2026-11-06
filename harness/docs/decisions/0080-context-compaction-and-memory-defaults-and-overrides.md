# 0080 · Context, compaction and memory: core defaults, named overrides

**Status.** accepted · 2026-10-25 (the user, in session); amended 2026-11-06: §2 and §3 by
[0115](0115-context-core-default-override.md), §5 and §6 by [0120](0120-compaction-a-tool-with-a-prompt.md)
**Date.** 2026-10-25
**Amends.**
- [plan 12](../plans/12-memory.md): memory reaches the agent as core's tools, written through them
  under `mem.write`; recall at turn start is optional;
- translation #8 in [`plans/00-overview.md`](../plans/00-overview.md): a default compactor, and
  core's `context.compact` tool;
- decisions [0013](0013-agent-personas-from-files.md) and
  [0021](0021-the-agents-extension.md): for the `summariser` and `compactor` roles, the agent's
  prompt replaces the harness's base prompt;
- [decision 0006](0006-session-event-thread.md): a `context.edit` entry;
- [`architecture.md`](../architecture.md) §4.3.

## Context

- **Core already builds the context.** The kernel assembles it in `turn.rs`, in a fixed order:
  - the base prompt, agent, spawned, tools and skills sections;
  - then the cache breakpoint;
  - then recalled memory, history and the newest input;
  - then a fit check, after which it either compacts or leaves out the oldest turns.
- **The seams exist but are not wired.** `MemoryRecall` and the `Compactor` trait (translation #8)
  are there. Production wires neither: no compactor, no memory provider, no interceptors. The
  kernel never summarises: with nothing to compact with, it leaves the oldest turns out and says
  so.
- **A compaction is a checkpoint.** The session store makes it one (`orrery-session/src/algebra.rs`):
  after a compaction, the rows it covers are replaced by its `Summary` in the model's view, never
  in the store. The `Summary` keeps what producing it cost.
- **Memory has no implementation.** Plan 12 defined a memory provider and a reference one. The
  reference provider was deleted with plan 39.
- **Roles can carry a prompt and a model.** Roles bind to agent definitions, which carry a prompt,
  a model and an effort.
- **Decision 0009 already places these parts with extensions.** Its split lists "system prompt and
  context sections, memory, compaction" on the extension side, with the built-in harness as the
  default set.

## Decision

1. **Four parts, each with a core default and an override.** The config key names an extension's
   registration, as `driver` and `router` do:

   | Part | Core default | Override |
   |---|---|---|
   | Context builder | the kernel's assembly, in process | `context = "<name>"` |
   | Context sections | none | declared by extensions; several compose |
   | Compactor | summarise with the `summariser` role | `compactor = "<name>"` |
   | Memory | none: nothing is built now | `memory = "<name>"` |

   An installed extension never replaces a part by being installed.
2. **Core keeps, whatever runs:**
   - the system sections and their order;
   - the tool descriptors (the visible set);
   - the cache breakpoint;
   - the newest input;
   - the fit check;
   - the recording.

   Nothing above the cache breakpoint changes from pass to pass.
3. **A builder works in edits.**
   - **Input:** the branch from its last compaction on, as entries (id, kind, tokens, preview),
     with the last entry it was shown (`since`).
   - **Output:** edits by entry id — omit, replace with text, insert.
   - **Applied by the kernel** after the cache breakpoint only, and recorded as a `context.edit`
     entry, so the session shows and replays what the model was sent (invariant 7).
4. **A context section** is text for one pass, placed after the breakpoint.
   - **Data first:** `fromState` names one of the extension's own state keys, read each pass with
     no call.
   - **Otherwise** the host asks `context.section` under a short deadline.
5. **Compaction happens two ways**, answered by the same compactor:
   - **at overflow,** the kernel calls the compactor — async, cancellable, charged to the turn
     (translation #8);
   - **on request,** the model calls core's `context.compact {upto?, focus?, instructions?}`
     before it overflows. `focus` is what to keep. `instructions` is text added to the
     summariser's prompt for that one compaction, steering what stays and what goes.
6. **A compaction is a checkpoint.**
   - Nothing before it reaches the model; it stays in the session.
   - Its `Summary` keeps its cost, price included, and the turn's cost counts it.
   - Every builder, section and interceptor sees the branch from the last compaction on.
7. **The default compactor is the `summariser` role.** Its prompt, model and effort are the
   user's:
   - an agent definition and a role binding (`[agents.summariser]`, `[roles] summariser =
     "summariser"`), or a persona file (decision 0013);
   - for the `summariser` and `compactor` roles, the agent's prompt **replaces** the harness's
     base prompt; for every other role it is still added.
8. **Memory is the memory tools.** Core defines them; the memory extension `memory = "<name>"`
   chooses implements them:

   | Tool | Does | Checked under |
   |---|---|---|
   | `memory.save {text, scope}` | keep something | `mem.write(<scope>)` |
   | `memory.search {query, scope?}` | find what was kept | `mem.read(<scope>)` |
   | `memory.forget {id}` | drop it | `mem.write(<scope>)` |

   - With none chosen the tools are not offered.
   - Recall at turn start — the implementation adding what it judges relevant, recorded as
     `Recalled` rows (plan 12) — is an optional method of the same contract, unused until one
     provides it.
   - **No memory implementation is built now.**

## Consequences

- **`orrery-kernel`:**
  - the assembly gets a name (`KernelContext`) behind a `ContextBuilder` trait;
  - `SummaryCompactor`, the new default, is measured on the fixture provider and a local model
    before it is on;
  - `CompactPlan` gains `focus` and `instructions`.
- **`orrery-tools`:** core's `context.compact` (offered when a compactor exists) and
  `memory.save`, `search`, `forget` (offered when a memory extension is chosen).
- **`orrery-session`:** the `context.edit` entry.
- **`wire.rs`:** host calls `context/build`, `context/section`, `memory/save`, `memory/search`,
  `memory/forget`, `memory/recall`, `compactor/compact`; hook kinds `context`, `section`,
  `memory`, `compactor`.
- **Evals** pin the compactor like any part, so two runs compare like for like.
- **Cost:** none by default. A builder costs a round trip per pass, sending only new entries'
  previews. A section from state costs nothing. The compactor costs one model call at overflow or
  on request.

## Open questions

- Whether recall at turn start, once an implementation provides it, is on by default or opt-in
  per profile.
