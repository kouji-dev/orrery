# 0122 · A2UI is how an extension or the agent describes UI

**Status.** accepted · 2026-11-08 (the user, in session, once [plan 50](../plans/50-a2ui-surfaces-and-mods.md) was built and tested)
**Date.** 2026-11-07
**Amends.** decision [0092](0092-components-are-structures-bound-to-data.md) §1, §2, §3 (the code
way), §4, §6, §8; decision [0088](0088-one-call-places-a-surface.md) §1; decision
[0086](0086-tier-2-fallback-then-text.md) §2 (where the sender's fallback rides); the extension
API's major, under invariant 10 (applied, not changed)

## Context

- An extension or the agent shows UI as a structure of `orrery/1` components bound to its data by
  our own forms (`{"$data": …}`, `"${…}"`, `visible`, comparisons, formats), placed with `ui.show`
  and updated with `ui.data` (decisions 0088, 0092, 0094).
- A2UI v1.0 is an open protocol for the same idea: flat components with ids, one data model per
  surface, `@path` and `@call` expressions with `formatString`, a press sent back as an `action`,
  and catalogs anyone defines in one standard format. Agents, renderers and tools already speak it.
- The user wants one standard format for every UI that is not the host's own, and wants `orrery/1`
  gone rather than two formats side by side.
- Measured on 2026-11-07 at `7f7e7898`: the binder `orrery-bind` is 1,948 lines, the catalog types
  (`orrery-proto/src/catalog.rs`) 1,387, the host facade (`orrery-harness/src/facades/components.rs`)
  1,067; the old binding forms appear in 46 files (`$data` 208 times); 15 files in our extensions
  build `orrery/1` nodes.

## Decision

1. **A2UI v1.0 is the format.** What an extension or the agent shows is an A2UI surface: a
   `createSurface` with its components and data model, then `updateComponents`,
   `updateDataModel` and `deleteSurface`. A press comes back as an A2UI `action`, its context
   already resolved. `orrery/1` structures, its binding forms, `ui.data` and `ui/event` go.
2. **Expressions are A2UI's.** A value is a literal, `{"@path": "<JSON Pointer>"}` (relative inside
   a list's template) or `{"@call": "<function>", "args": {…}}`. Text with values in it is
   `formatString`. A plain string is always literal text. The functions are the catalog's
   ([decision 0123](0123-our-catalog-in-a2ui-format.md)); nothing else runs.
3. **The wire stays AG-UI shared state.** The host applies each A2UI message to the shared state:
   a surface lives in two halves, its components at `/ui/components/<owner>#<id>` and its data model at
   `/data/<owner>/<id>` (where clients already bind from), and each message becomes a `STATE_DELTA`. The placed node in the UI document names the surface. A stock
   AG-UI client reads A2UI-shaped state, and where nothing draws the text form is used, as today
   (decision 0086 §5). A2UI messages are never a second wire.
4. **The client still binds, with one binder** (decision 0095 stands). `orrery-bind` resolves A2UI
   expressions, templates and `Show` against the data model, and gives every first-party client
   the same bound tree, check and text form. An input writes what is typed into the surface's
   data model inside the client; nothing leaves the client until an action is pressed, and that
   action's context reads the typed value.
5. **Where a surface goes, and its fallback, ride in A2UI's own extension slots.**
   `createSurface.metadata.extensions.dev_getorrery` carries `place` and `title`. A component's
   `metadata.extensions.dev_getorrery.fallback` carries its sender's fallback, made of the
   catalog's components; decision 0086's order is unchanged. `dev_getorrery` follows A2UI's
   naming rule for third parties.
6. **One way in for every caller.**

   | Caller | Route |
   |---|---|
   | An extension | A2UI messages over its wire (`ui/a2ui`), for the surfaces it owns |
   | The agent | The core tool `ui.show`: a declared surface by name with its data, or a whole surface. Searchable, not declared (decision 0082) |
   | The person | Config, as before (`[ui.placements."<id>"]`, decision 0088 §1) |

   A caller changes only what it placed (decision 0088 §2).
7. **A tool result's surface is an A2UI surface** of the same catalog (`$surface`, decisions 0021
   and 0025).
8. **`orrery-ext/2`.** Removing `orrery/1` makes some valid manifests and calls invalid, so the
   extension API's major moves (invariant 10). The host still loads an `orrery-ext/1` extension
   that uses none of what was removed: `[[provides.components]]`; `component` and `data` on
   `[[provides.placements]]`; `[provides.actions]`; `ui.show` with a `surface`, `component` or
   `structure`; `ui.data`; `ui/event`; and an `orrery/1` `$surface`. One that does is refused at
   load, naming the key or call, what replaces it and the docs page.

## Consequences

- `orrery-proto`: A2UI's message types; the bound `Node` tree stays what clients draw.
- `orrery-bind` is rewritten around A2UI expressions. Its fixtures
  (`clients/conformance/binding/`) are rewritten by a script, and A2UI's reference library
  (`@a2ui/web_core`) checks the functions both sides share in tests.
- The host facade takes A2UI messages, checks each against the catalog's JSON Schema naming the
  path that failed, stores it as AG-UI state and routes actions (built-in events:
  [decision 0124](0124-mods-a-surface-is-one-json-file.md) §7).
- Clients: the drawing of every component that is kept is unchanged; inputs write to the data
  model; actions go out as A2UI. ratatui, Ink and `@getorrery/chat` move together (decisions 0096,
  0101).
- SDKs: the Rust builder and the Node types emit A2UI. The 15 files in our extensions that build
  `orrery/1` nodes move to the builder.
- Docs: every page that shows `$data` or `orrery/1` is rewritten when this is built.
- Drawbacks:
  - Documents grow: every component carries an id, and children are listed by id.
  - Text with values is longer (`formatString` rather than `"${…}"`). That is on purpose: a plain
    string never runs.
  - Two majors of the extension API live side by side for a while, and the load check must know
    everything `/1` could use.
  - A2UI moves fast (v1.0 broke v0.9). We pin v1.0 and move only by decision.

## Open questions

- When `orrery-ext/1` stops loading at all.
- Whether `ui/a2ui` also carries A2UI's `callAgentFunction` (a client asking the owner for a
  value), or only `action`.
