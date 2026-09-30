# 0033 · The view switcher lists what runs, and what you are looking at

**Status.** accepted — settled with the user on 2026-09-28
**Date.** 2026-09-28
**Amends.** decision [0031](0031-task-indicator-and-agent-views.md) §4 (the view switcher); decision [0018](0018-steady-caret.md) (where the caret is drawn)

## Context

After a sub-agent finished, it stayed in the footer's view switcher
(`main · sub-1`) for good. Separately, `|` marks flashed across the screen —
on the logo, on the running marks, in the input — while anything animated.

## Decision

### 1. Who is in the switcher

- `main`, every agent that is **running**, and the agent whose view is
  **open**.
- A finished agent stays only while its view is open. When the person leaves
  it, it is removed from the switcher. It stays reachable from the tasks
  list and from `agent_inspect`.

### 2. How an entry looks

| State | Drawn | No colour |
| --- | --- | --- |
| running | normal | name |
| done | green | `name ✓` |
| failed, budget stop, killed | red | `name ✗` |
| stopped by a person | dim | `name ■` |
| the open view | selected (inverse) | `›name` |

The view's header uses the same state and colour.

### 3. No flashing cursor

The terminal's own cursor is hidden while a frame is drawn and shown only
where typing goes, after the frame. Where the terminal supports it, a frame
is written as one synchronized update. Every client does the same; the
conformance checks a frame's output never moves a visible cursor.

## Consequences

- The host's switcher node carries each entry's state; both clients draw
  it with a conformance fixture.

## Open questions

None.
