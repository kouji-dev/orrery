# 0092 · Components are structures over the catalog, bound to data

**Status.** accepted · 2026-10-31 (the user, in session); §5 amended by [0095](0095-one-binder-in-rust.md) (one binder, in Rust, compiled to WebAssembly for the TypeScript clients); §1–§4, §6 and §8 amendments proposed by [0122](0122-a2ui-is-the-ui-format.md) (A2UI is the format), §3 by [0124](0124-mods-a-surface-is-one-json-file.md) (a declared surface is one JSON file)
**Date.** 2026-10-31
**Amends.** decision [0088](0088-one-call-places-a-surface.md) §6 ("nothing reactive is
added"); decision [0002](0002-declarative-ui-tree.md) §2 (the `component` node);
`architecture.md` §6.1 (what the kernel diffs) and §6.2 (what an extension describes)

## Context

- Since plan 41 an extension, the agent or the person can place a surface in the thread, a pane,
  the band or the status line ([decision 0088](0088-one-call-places-a-surface.md)). The surface is
  a fixed tree: to change one value the sender sends the whole tree again, and nothing a person
  presses reaches the extension except through `person.ask`.
- An extension cannot ship drawing code ([decision 0085](0085-the-client-draws-extensions-place.md)),
  and it must not: one session is drawn by several clients in several languages
  ([decision 0091](0091-ui-ground-rules.md)).
- The user wants two ways to show something: a file that says "this pane, here, shaped like this,
  with this data", and a real extension whose code computes the data. Both must keep AG-UI at the
  centre: shared state, JSON Patch, nothing beside it.
- The field converged on the same shape: a catalog of components, a structure that references
  them, a data model bound by path, actions back (A2UI, Empryo's morphs, MetaMask Snaps,
  Flutter's remote widgets).

## Decision

1. **A component is a structure and its data.** The structure is a tree of components from the
   Orrery catalog ([decision 0094](0094-the-catalog-orrery-1.md)) only. Its values read the data
   by JSON Pointer (RFC 6901), the same pointers AG-UI's `STATE_DELTA` uses. The data is one JSON
   object, described by a JSON Schema that also gives its defaults.

2. **Bindings are small and hold no code:**

   | Form | Meaning |
   |---|---|
   | `{"$data": "/failed"}` | the value at that pointer |
   | `"${/failed} failed"` | a string with values put in |
   | `"rows": {"$data": "/runs"}` | a list or table bound to an array; pointers inside are relative to each item |
   | `"visible": {"$data": "/failed", "gt": 0}` | shown only while the comparison holds (`eq`, `ne`, `gt`, `ge`, `lt`, `le`, `in`, `empty`, combined with `all` and `any`) |
   | `{"$data": "/failed", "gt": 0, "then": "error", "else": "ok"}` | one value or another |
   | `"format": "duration"` | `duration`, `bytes`, `number`, `percent`, `relative`, `date` |

   Anything harder is computed by code into the data.

3. **Two ways to declare, the same result:**
   - **Declared, with no process.** A manifest with `runtime = "none"` declares components
     (`[[provides.components]]`) and fills its placements (`[[provides.placements]]` gains
     `component` and `data`). The data comes from a file in the workspace, re-read when it
     changes and needing a `read` grant, or from values the host already holds (`$session`,
     `$cost`, `$git`, `$tasks`). A pressed button runs a declared action
     (`[provides.actions.<name>]`): `send` (a message to the agent, shown as the extension's,
     never as the person's) or `command` (a slash command).
   - **Code.** An extension in any language shows a component (`ui.show {id, placement,
     component, data}`, or an inline `structure`), updates its data
     (`ui.data(id).set(object)` or `.patch(ops)` with RFC 6902 operations), and gets each
     action as `ui/event {id, action, value}`.

4. **On the wire it is AG-UI shared state, and nothing else.**
   - Structures live under `/ui/components/<ext>.<name>`. They are sent once and cached by the
     client.
   - Each instance's data lives under `/data/<owner>/<id>`.
   - A placed node of type `component` names its structure and its data pointer.
   - Every change is a `STATE_DELTA`. A `set` of the whole object is diffed by the host into the
     smallest patch, so the kernel still diffs and extension code stays trivial (§6.1).
   - A stock AG-UI client reads `/data/...` as ordinary shared state, and a script on `--json`
     does the same.

5. **The client binds.** Each first-party client puts the data into the structure and draws it.
   There is one binder in Rust (the host and ratatui) and one in TypeScript (Ink and the web
   shell), held to the same fixtures. The host keeps the Rust binder to validate, to give the
   text form, and for headless output.

6. **What stays in the client:** scroll, focus, expanded or collapsed, the selected tab, text
   typed but not yet submitted. Each client keeps its own and sends none of it. Only a
   committed action (a press, a submit, a choice) goes to the owner, as `ui.intent {node,
   action, value}`. Inside a list or table, `value` names the item.

7. **Checked, and failing with the fix.** A structure is checked against the catalog's schemas
   when it is declared or shown, and refused naming the JSON path and the component. A data
   update is checked against the component's schema, and a refused update names the path while
   the last good data stays drawn. Sizes and update rates are `[limits]` keys
   ([decision 0077](0077-limits-on-extensions-are-config-keys.md)).

8. **The agent uses components by name.** `ui.show` takes `component` and `data` (or a
   structure), so the model sends data rather than whole trees. It stays a searchable tool
   ([decision 0082](0082-which-tools-the-model-is-offered.md)).

9. **New props are camelCase,** as AG-UI's own fields are. Existing snake_case props keep
   working and move later, additively, with aliases.

## Consequences

- `orrery-proto`: the `component` node, structures, the `/ui/components` and `/data` roots.
- New code: the Rust and TypeScript binders; the host's data store per instance (diff, check,
  text form, log); a loader for `runtime = "none"` manifests with a file watcher and host values.
- `orrery-ext-api`: `[[provides.components]]`, `component` and `data` on placements,
  `[provides.actions]`, `ui/data` and `ui/event`. `context-api.json`, both SDKs, docs and
  fixtures follow.
- Every first-party client binds and draws; `orrery-agui` carries the new state roots.
- Decision 0085 stands: an extension still never draws.
- Drawbacks:
  - Two binders must stay identical, which the shared fixtures enforce.
  - The binding language is deliberately weak; logic moves to code mode.
  - Every data update is session content, so a pane that updates often grows the log. Updates
    are coalesced and capped by `[limits]`.
  - Structures and data make AG-UI state bigger, sent once and then patched.
  - A stock AG-UI client sees the data but not the drawing.

## Open questions

- Data sources beyond files and host values (a command, a URL), which need grants and polling:
  after version 1.
- Whether a selected tab should be shareable between attached clients.
