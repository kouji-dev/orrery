# 0031 · The task indicator, and a view per agent

**Status.** accepted — settled with the user on 2026-09-28
**Date.** 2026-09-28
**Amends.** decision [0027](0027-attached-and-background-tasks.md) §1 and §5 (a count in the status line; `/tasks`); decision [0024](0024-tool-calls-are-folded-lines.md) open question 1 (where a sub-agent's lines go)

## Context

Plan 32 put `N tasks` in the footer, hidden at zero, and opened the list only
by typing `/tasks`. Nothing could be reached by keys, and a sub-agent's work
was visible only as one block in main's thread. Each agent is a thread of its
own, like main, and a person should be able to watch it.

## Decision

### 1. The indicator

- Shown in the footer whenever anything runs, by kind:
  `2 agents · 1 background task`. Hidden when nothing runs.
- It counts every running agent, attached ones (`/code-reviewer …`) included,
  and every running process.

### 2. Reaching it by keys

| Focus | ↓ | ↑ | Enter / click |
| --- | --- | --- | --- |
| thread | scrolls; at the bottom, to the input | scrolls | as today |
| input | history, and at the newest entry with the caret on the last line, **to the indicator** | history, then to the thread | sends |
| indicator | — | back to the input | **opens the list** |

The focused indicator is drawn as selected (inverse, or `›` with no colour).

### 3. The list

- The tasks list opens pinned above the input, as plan 32 drew it. The
  footer shows its keys.
- ↑↓ select; **Enter** on an agent switches the view to it (§4); Enter on a
  process shows its log (§4); `x` or ✕ stops the row; Esc closes the list and
  gives focus back to the input.
- Mouse: a click on a row is Enter; a click on ✕ stops it.

### 4. A view per agent

- Every agent — attached or background — has its own thread view: its
  brief, its steps, its tool lines (folded, decision 0024), its report.
- Switching changes the whole thread area. A header line says whose thread
  it is: `dir-finder-1 · running · 3m · 8 turns`.
- The footer carries a **view switcher** while more than one view exists:
  `main · dir-finder-1 · dir-finder-win-2`, the current one selected. It is
  reached like the indicator (↓ from the input) and ←→ moves along it;
  Enter switches. Selecting `main` goes back to main's thread.
- **Typing in an agent's view sends to that agent**: the input steers it,
  as a message into its inbox. The input's label says who it goes to.
- A process's view is its log, read-only, followed live.
- Main's thread shows only the agent's block (running, then its result). A
  sub-agent's tool lines live in its own view — the answer to 0024's open
  question 1.

> Amended by [0033](0033-view-switcher-states.md): the switcher holds main, running agents and the open view, with state colours.

### 5. The contract

The host declares all of it (invariant 12): the indicator, the list, the
view header, the switcher and the focus order. Every client implements it
with a conformance fixture. On the wire: `view.switch { agent }` from the
client; the host sends that view's thread from its start, then live.

## Consequences

- `/tasks` stays as the typed route to the list.
- Resume reopens on main's view.
- The json client and `run -p` have no views; `agent_inspect` (decision
  0030) and `orrery session show <id> --agent <id>` are their route.

## Open questions

1. Ratatui's inline (non-fullscreen) mode: whether it gets views, or only
   the list.
