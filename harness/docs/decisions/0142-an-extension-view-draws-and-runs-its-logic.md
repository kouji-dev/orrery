# 0142 · An extension's view draws and runs its own logic

**Status.** accepted · 2026-11-22 (the user, in session: "an extension also has the logic", "allow the users to do the same")
**Date.** 2026-11-22
**Amends.** decision [0085](0085-the-client-draws-extensions-place.md) ("no extension drawing code"), decision
[0091](0091-ui-ground-rules.md) rule 2 (extensions compose catalog components and never draw), decision
[0124](0124-mods-a-surface-is-one-json-file.md) §1 (a surface is one JSON file: it may now be a module instead),
decision [0083](0083-asking-and-telling-the-person.md) (custom components, inside a view)

## Context

- A mod today (decision 0124) is one JSON file: catalog components bound to data, no code. It cannot run git and
  parse the output, keep its own state, or draw a diff the catalog has no component for.
- Herdr's `better-changes` mod is about 130,000 characters of JavaScript that runs git, parses it, and draws the
  changes panel and the diff. That is the kind of extension the user wants people to write, without Herdr's lack of
  a sandbox.
- The user does not want a separate "mod" concept: there are extensions, and an extension may show UI.

## Decision

1. **`[surface.<id>]` takes either `path` or `entry`, never both.** `path` is the JSON surface of decision 0124,
   unchanged. `entry` is a JSX module (`.jsx` or `.tsx`): a **view**.

   ```toml
   [surface.panel]
   entry = "views/panel.tsx"
   place = "pane.right"
   title = "Changes"
   ```
2. **A view draws and runs its own logic, in JSX, as the app's own shell does** (decision 0141 §2). It draws with the nsh components re-exported, pinned, by
   `@getorrery/app/ui`, and imports `@getorrery/app` for everything else (decision 0143). (`@getorrery/ui` is the
   existing design-system package and is not this.)
3. **A view runs in the app, in its own QuickJS VM, with nsh's `host` capability only.** It has no file, network or
   process access of its own. Every such call goes through `@getorrery/app` to a node and its policy engine.
4. **Places.** A view takes `place` in `orrery.toml`: `pane.left`, `pane.right`, `below`, or `tab` (a view that
   opens as its own tab: a CI board, a dashboard). The person's layout overrides it (decision 0146).
5. **A view never draws** a permission prompt, a trust prompt, a secret field, an agent's terminal, or another
   extension's block. Those are the host's (invariant 12, as amended by 0146).
6. **A view that fails keeps its block.** A load error, a thrown error or a VM over its budget shows in the view's
   block with what to do; the tabs keep working.

## Consequences

- `orrery_ext_api::manifest::SurfaceDecl` gains `entry`, `place` and `title`; the manifest refuses a surface with
  both or neither of `path` and `entry`, with the fix.
- An extension with an `entry` surface needs `api = "orrery-ext/2"` (no new API version: the fields are additive).
- JSON surfaces stay the way an extension in any language shows UI without JavaScript. The app draws them once the
  catalog moves to nsh (plan 53, step F6); until then they show in Orrery's own agent.

**Limits.**
- Views are JSX only (`.jsx`, `.tsx`). Any language stays true for an extension's process and its JSON surfaces.
- One VM per view costs memory; nsh bounds each at 256 MB, a call at 2 s and a bundle's evaluation at 10 s.
- Every machine call is a round trip to the node, slower than an in-process call.
- A view cannot import another extension's files; it reaches another extension through `call` (decision 0143).

## Open questions

- Whether first-party views may be compiled Rust components for speed, under the same places and limits.
