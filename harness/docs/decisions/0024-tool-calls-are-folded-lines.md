# 0024 · Every tool call is one folded line; its output opens on demand

**Status.** accepted — settled with the user on 2026-09-27; the open question below is not
**Date.** 2026-09-27
**Amends.** the tool-call element as drawn today (`▾ ✓ builtin.read`, its arguments, then its output, expanded); decision [0005](0005-reasoning-folded-and-instant-stop.md) (Ctrl+O opened the newest reasoning only); the sub-agent filter of 2026-09-27 (a sub-agent's calls were hidden from the thread entirely)

## Context

- **The main agent's tool calls** are drawn expanded: arguments, then the
  whole output.
- **A sub-agent's tool calls** were, until today, drawn the same way in the
  main thread. A creator that globbed a directory put hundreds of paths in
  the thread and made the TUI lag.
- **The first fix** hid a sub-agent's calls completely, which also removed
  any trace of what the agent did.
- **Ctrl+O and a click** open only reasoning and agent results.

The user's rule, for everybody:

- show that a tool ran, never its output by default;
- the output is one action away.

## Decision

### 1. One line per call, folded

Every tool call is drawn as **one line**: its state, its name, and its main
argument, cut short with `…` when it is long. The main agent's calls and
every sub-agent's calls follow the same rule.

```
✓ bash  git diff --stat -- src/app/…
✓ read  src/lib/http.ts
● glob  **/*.rs
```

- **Main argument:** for now one rule, until each tool can declare its own
  line: `bash` → the command, `read` / `write` / `edit` → the path,
  `glob` / `grep` → the pattern, anything else → its first string
  argument.
- **The output is not drawn.** It is kept, and drawn only when the line is
  opened.

### 2. Opening: a click or Ctrl+O

- **A click on a line** opens or folds that line.
- **Ctrl+O** opens or folds the **last expandable item** in the thread,
  whatever it is: a tool line, an agent's result, or reasoning.
- An open line shows its arguments and its output, bounded by the tool's
  output budget as today.

### 3. Sub-agents' calls come back, folded

A sub-agent's tool calls reach the thread again, as the same folded lines.
The earlier filter that hid them is replaced. Nothing large is drawn until
someone opens it, so the lag does not return.

## Consequences

- Both clients draw the tool-call element folded by default. It gets a
  conformance fixture and a design golden update.
- Rendering cost is one line per call. Output is laid out only when opened.

## Open questions

> Question 1 answered by [0031](0031-task-indicator-and-agent-views.md) §4: a sub-agent's lines live in its own view.

1. **Where a sub-agent's lines go:** flat in the thread (as built now), or
   inside the agent's block. Deferred by the user.
2. **Per-tool line format:** each tool declaring how its line looks.
   Deferred; the one rule above until then.
