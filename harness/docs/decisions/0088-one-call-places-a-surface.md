# 0088 · One call places a surface: for the person, an extension and the agent

**Status.** accepted · 2026-10-31 (the user, in session) — §6 amended by [0092](0092-components-are-structures-bound-to-data.md) (data bound to a structure, updated by patches); §1 amendment proposed by [0122](0122-a2ui-is-the-ui-format.md) (A2UI messages), §5 and the open question on changing a host element by [0124](0124-mods-a-surface-is-one-json-file.md) (`[surface.*]`; attach, never replace)
**Date.** 2026-10-31
**Amends.** the `ui/surface` call (only during a tool call); `architecture.md` §6.7 (view
bindings, specified and never wired); decision [0083](0083-asking-and-telling-the-person.md)
(telling the person gains placements)

## Context

- An extension draws a surface only while one of its tool calls runs (`ui/surface`), or as that
  call's result (`$surface`, decisions 0021 and 0025).
- View bindings (`architecture.md` §6.7: a loop event bound to a surface and a placement, moved
  by `[views."<event>"]`) are built in `orrery-ext-api` and installed by `views-default`, but
  the host never uses them.
- The agent can show something only through a tool someone wrote for that purpose.
- Every extension, ours included, runs in its own process and starts after the screen
  ([decisions 0066](0066-every-extension-is-a-process.md),
  [0071](0071-the-tui-opens-before-extensions-are-up.md)).

## Decision

1. **`ui.show {id, placement, surface, fallback?}` and `ui.hide {id}`.** One checked call for
   every caller. The same id replaces in place (decision 0025); a new placement moves it.

   | Caller | Route |
   |---|---|
   | The person | `[ui.placements."<id>"]` in `config.toml`. The `/ui` command lists placements and moves, hides or saves them, always as config keys (decision 0003). Closing one surface (its ✕, or Esc while it has focus) only dismisses it for this session, as dismissing a notice does; it is not configuration |
   | An extension | `ctx.ui.show` and `ctx.ui.hide` (wire `ui/show`, `ui/hide`), any time after `ext/load` |
   | The agent | the core tools `ui.show` and `ui.hide` |

2. **Policy.** A new rule kind, `ui(<placement>)`, in `[permissions]` (the agent) and
   `[permissions."ext:<id>"]` (an extension), with the usual deny, ask and allow lists. By
   default both are allowed every placement. A denial names the rule that denied it.
   **A caller changes only what it placed;** the person changes anything, through `/ui` or
   config.
3. **Labelled.** Every placed surface carries its owner (`ext:<id>`, `agent` or `config`) and
   is drawn with it ([decision 0076](0076-every-message-says-who-produced-it.md)).
4. **Lifetime.** A config placement persists. What an extension or the agent places at runtime is
   session content: recorded in the session, shown again on resume, and gone with the session
   unless the person saves it as config.
5. **Startup.** A manifest declares its default placements (`[[provides.placements]]`: id,
   placement, title). The host draws them at once, in their loading state, before the extension
   is up, and the extension fills them after `ext/load`. No new event: `ext/load` is the start,
   and the bus's `session` events (opened, resumed) are the rest.
6. **Updates are hooks.** An extension shows again on the events it subscribes to; the host
   diffs and sends JSON Patch. Nothing reactive is added.
7. **View bindings are wired.** The host projects bound loop events through the view registry,
   and `[views."<event>"] placement` moves them, as `architecture.md` §6.7 specified, with the
   new placements.
8. **The agent's tools are searchable, not declared**
   ([decision 0082](0082-which-tools-the-model-is-offered.md)): their schema stays out of every
   request until the model looks them up. The host checks a surface against each element's props
   schema and refuses it naming the path that failed.

## Consequences

- `wire.rs`: `ui/show`, `ui/hide`; `ui/surface` keeps working during a call.
  `context-api.json`, the Rust SDK and `@orrery/ext` gain them. The manifest gains
  `[[provides.placements]]`. All additive (invariant 10).
- `--json`: `CUSTOM orrery.placed {id, placement, owner, surface, text}` and
  `CUSTOM orrery.unplaced {id}`. `orrery run -p` prints nothing for a placement.
- Config: `[ui.placements."<id>"] placement`, `[views."<event>"] placement`.
- Drawbacks:
  - The agent's call stays in its history: every surface it places costs input tokens on later
    turns. Keep them small; a context builder may trim old ones
    ([decision 0080](0080-context-compaction-and-memory-defaults-and-overrides.md)).
  - A placement can surprise the person. It is always labelled, and `/ui` removes it.

## Open questions

- Whether the agent's default for `ui(...)` should be `ask` rather than `allow`.
- Changing a core element's props in place (as Claude Code mods do with `next(e)`) rather than
  replacing a whole surface. Later.
