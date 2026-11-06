# 0115 · What the model is sent: core, Orrery's default, your override

**Status.** accepted · 2026-11-06 (the user, in session; built by [plan 49](../plans/49-the-context-the-model-is-sent.md))
**Date.** 2026-11-06
**Amends.**
- [decision 0080](0080-context-compaction-and-memory-defaults-and-overrides.md) §2 and §3: the top may
  change at a turn boundary, and a builder may answer it;
- [`architecture.md`](../architecture.md) §4.3;
- [`vision.md`](../vision.md) §2, the Context row.

Honours invariants 1, 2, 3, 8 and 11, and principles 1 and 5. No invariant moves.

## Context

- **The user, 2026-11-06:** how an agent is first constructed, and how it acts between turns, is the
  person's to decide. Orrery ships one implementation of all of it, and anyone can replace it. Every
  part therefore has three layers: what core keeps, what Orrery does by default, and what a person
  overrides.
- **Before this:** decision 0080 made the builder, sections, compactor and memory replaceable. A
  builder edits history only. The top of the prompt is joined once at build, and 0080 §2 says nothing
  above the cache breakpoint changes.
- **What the model got, recorded from v0.3.2:** `You are Orrery, a coding harness.`, a tool list that
  is also in the request's `tools` field, and the full body of every skill. No instruction file.
- **What providers charge for.** A cache matches from the start of the prompt, in the order tools,
  system, messages. Any change there resends everything after it at the write price. On Claude Opus 5.5
  a cache read is $0.20 per million tokens and a write is $5. OpenAI's cache also matches the whole
  prefix, tools included.
- **What Claude's newest models check.** On Opus 5.5, Sonnet 5.5, Fable 5.1 and Haiku 5.5, a thinking
  block is bound to the `system`, `tools` and messages before it. Editing them invalidates later
  blocks, and accounts created from 2026-08-31 get a 400. Appended messages and server-side clearing
  do not count as edits.

## Decision

### 1. Every part has three layers

| Part | Core keeps, whatever runs | Orrery's default | Your override |
|---|---|---|---|
| The top at the start | §2 | Base prompt, instruction files, tool offer, skill index ([0116](0116-project-instructions-and-root.md), [0117](0117-skills-an-index-and-a-load.md), [0118](0118-finding-tools-on-demand.md)) | `systemPrompt`; a builder's `top` |
| The top between turns | Changes only at a turn boundary, and is recorded | Unchanged until a checkpoint | A builder's `top` with `everyTurn` |
| The log inside a turn | The newest input and the round in flight are not edited | What is loaded is appended | A builder's `build` edits; context sections |
| Which tools are offered | The visible set is the ceiling; every call is checked | Core tools declared, big groups found on demand ([0118](0118-finding-tools-on-demand.md)) | `tools.selector`; `tools.hide` and `show` |
| Skills | Trust and `scope` | An index and a load ([0117](0117-skills-an-index-and-a-load.md)) | A builder's `top` may change the index; a selector may hide the load tool |
| Tool output | A hard ceiling per call | Capped, kept in a file, cleared when room is needed ([0119](0119-tool-output-capped-and-cleared.md)) | `tool.after`; a builder's edits; the keys |
| Compaction | A checkpoint, recorded with its cost | The `summariser` role, then a rebuild of the top ([0120](0120-compaction-a-tool-with-a-prompt.md)) | `compactor = "<name>"`; `[agents.summariser]` |
| Memory | Decision 0080 §8 | None | `memory = "<name>"` |

Orrery's default is built on the same seam an override uses. Where it is not, that is the bug
([`plans/19`](../plans/19-extension-seams.md), "The rule"). An installed extension replaces nothing until
`config.toml` names it (0080 §1).

### 2. What core keeps

1. **What is sent is recorded,** so the session shows and replays it. A change of the top is a new
   `context.top` entry; an edit stays a `context.edit` entry.
2. **The visible set is the ceiling.** A builder writes text. It cannot add a tool or widen a grant, and
   every call is still checked (invariants 1, 2 and 8).
3. **Text a project controls loads only in a trusted workspace.**
4. **A request must fit the window.** If it cannot, the turn stops with a value and a fix that names what
   fills the window (invariant 11).
5. **The newest input reaches the model.**
6. **The top does not change inside a turn.** A tool round in flight has to go back with its reasoning,
   and that reasoning is bound to the prompt that produced it. Anything decided inside a turn is appended
   to the log, and a rebuild waits for the turn to end.

### 3. Three zones

| Zone | Holds | Changes |
|---|---|---|
| **The top** | `system` and the request's `tools` | At a turn boundary at most |
| **The log** | Messages, tool results, loaded schemas and skill bodies, a folder's instructions | Only grows until a checkpoint |
| **The tail** | Context sections and reminders for this turn | Every turn |

A **checkpoint** is a compaction: the one moment the log is replaced and the top is rebuilt by default.

Context sections move from before the history to the tail. Before the history, a section that changes
misses the cache for all the history after it, which is what decision 0080 §4 meant to avoid.

### 4. Orrery's default: frozen between checkpoints

Orrery keeps the top frozen from the start of a session to the next checkpoint, loads by appending, and
unloads in batches. This is a default, chosen for cost, and not a rule of core.

### 5. Replacing the top

A builder named by `context = "<name>"` may answer the top as well as the log. Both methods are optional:

```ts
contextBuilder: {
  name: "review-mode",
  everyTurn: false,                // true: asked at every turn boundary too
  top({ reason, agent, sections, focus, summary }, host) {
    return [...sections, { name: "mode", text: "Review only. Change nothing." }];
  },
},
```

- **When:** `reason` is `start` (each agent, as it starts), `checkpoint`, or `turn` when `everyTurn` is
  set. A builder with no `top` costs nothing.
- **Given:** the sections Orrery's default would send (`base`, `environment`, `instructions`, `tool-groups`,
  `spawned`, `skills`, and `focus` after a compaction with a prompt), so a builder can edit them or start over.
- **Answers:** sections in the order to send them, or nothing to keep them. Core adds the tool section
  when a provider needs one.
- **Deadline:** `limits.interceptorMs."context.top"`, 2000 ms by default. With no answer the last top
  stays, or the default at `start`, and a notice names the extension and the key.

### 6. The kernel asks, each provider carries out

| Operation | Claude's newest models | A provider with neither feature |
|---|---|---|
| Add an instruction | A `system` message appended to `messages` | Marked text in the next message |
| Load a tool | `defer_loading` and `tool_reference` | Added to `tools`, one cache miss |
| A reminder for one turn | `clear_at` (beta), else text after the tool results, kept | Sent for that turn only |
| Clear old results | Server-side clearing | Edit history, one cache miss |
| Rebuild the top | New `system`; reasoning from before it is no longer sent | New `system`, one cache miss |

A provider declares what it can do in `ContextOps`, per model, as data that crosses the wire with its other
declarations. A setup with its own endpoint gets none of it. Nothing else in core names a provider (invariant 4).

### 7. A person can see it

`/context` and `orrery context <session>` show what fills the window by part, what is loaded, what was
cleared and what the top last changed for. The board is `H2-Context-18-context`.

### 8. Sub-agents use the same assembly

A sub-agent's prompt goes through the same default and the same override, with `at.agent` saying which
agent it is. Nothing here is built for them apart.

## Consequences

- **`orrery-kernel`:** the assembly in `shape.rs` takes its sections from a `TopBuilder`, with Orrery's
  default behind the same trait. Sections move to the tail; `message_breakpoint` follows them.
- **`orrery-session`:** a `context.top` entry.
- **`wire.rs`, `context-api.json`, both SDKs:** the host call `context/top`, with a binding test, a page
  and a fixture (decision 0073).
- **`orrery-provider`:** additive capabilities for §6, carried out in each provider.
- **Costs and drawbacks:**
  - a builder with `everyTurn` costs a round trip per turn and, if its answer changes, a cache rewrite
    of everything sent so far;
  - on Claude's newest models a change of the top also drops the reasoning before it;
  - a frozen top means a change to `AGENTS.md` reaches the model at the next checkpoint or session.
- **Restrictions:** no change of the top inside a turn (§2.6), and no way for a builder to add a tool.
- **Rules out:** a default that edits the top per pass, and an extension replacing a part by being
  installed.

## As built

- **Where Orrery's defaults live:** in the host, behind the seams, as decision 0080 placed them: reading a file
  needs no process, and a default should cost no round trip. Decision 0099 points the other way ("everything
  that runs and can be swapped is an extension"). The user went ahead with this recommendation; moving them later
  changes no seam.
- **The one exception to §2.6:** on a provider that cannot load by reference, a found tool joins the request's
  `tools` inside a turn, at one cache miss, as §6 says. No such provider binds reasoning to it.
- **Named parts reach the run path.** `context`, `compactor`, `memory`, `tools.selector`, `mcp.connector`, the
  `summariser` role and `[limits]` were read only by `ResolvedConfig::from_layers`; the CLI's run path ignored
  them. It reads them now (`NamedParts`).
- **The checkpoint is recorded** (`context.checkpoint`), so a prompt and a compactor's top outlive the process
  that compacted: `orrery session compact` is one process and the next turn another.

- **`orrery session show` shows the top,** not `orrery replay`: replay re-encodes turn rows into a thread, and a top is
  not a turn. §2's "replays" holds for the record, which the store keeps.

## Open questions

- Whether a future default should change the offer by task. A selector can already do it.
