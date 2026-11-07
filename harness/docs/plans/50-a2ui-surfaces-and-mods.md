# Plan 50 · A2UI surfaces, our catalog, and mods

**Status.** Written 2026-11-07 for the user's validation. Nothing is built, and nothing starts until the user says so.
**Goal.** Everything that is not the host's own UI is A2UI v1.0 in our own catalog. An extension or the agent shows it,
one JSON file declares it, a mod places it in the host's places or under its parts, and every first-party client draws
it, the TUI first. `orrery/1` goes.
**Covers.** Decisions [0122](../decisions/0122-a2ui-is-the-ui-format.md),
[0123](../decisions/0123-our-catalog-in-a2ui-format.md),
[0124](../decisions/0124-mods-a-surface-is-one-json-file.md).
**Replaces.** The format half of [plan 42](42-components-and-the-catalog.md). Its drawing code stays.
**Mockups.** To draw in step 0: a pane holding several mods as tabs, `after.tool`, `after.message`, a stacked band with labels, the standalone inputs
(`TextField`, `CheckBox`, `ChoicePicker`) and the reach card of a declared mod. Each says "not built · plan 50".
Drawn so far on one page, `design/genui/index.dc.html`: every mod running in the ADE, the TUI (120, 80 and 40 columns)
and the phone, each beside its file and the A2UI messages it sends, from the design system's classes plus two it gained
for this (`.o-band`, `.o-attached`). The inputs and the reach card are still to draw.
**Evidence.** Measured on 2026-11-07 at `7f7e7898` (the sizes in each step). In a scratch folder, outside the repo,
A2UI v1.0 surfaces with feeds, prompt actions and a calculator passed A2UI's JSON Schemas (`ajv`) and ran through A2UI's
reference library (`@a2ui/web_core`).

## Impact check

- **Levels touched:** UI, Extensions, Config (`[surface.*]`; settings in `[extensions.<id>]`), Tools (the agent's
  `ui.show`).
- **Invariants:** none moves.
  - 10 is applied: the API's major becomes `orrery-ext/2`, and a `/1` extension still loads when it uses nothing
    that was removed.
  - 12 holds: an attached surface sits under a host part and never replaces it; `input`, `consent` and `trust` take
    nothing.
  - 1 holds: a feed reaches only the hosts and files its reach card lists.
  - 9 holds: feeds and rules run in the host, beside the loop, and never block it.
- **Decisions amended:** 0086 §2, 0087 §1, 0088 §1 §5, 0090, 0091 rule 4, 0092 §1–§4 §6 §8, 0093 §3. 0094 is
  superseded.
- **What breaks:**
  - an extension that uses `orrery/1` (`[[provides.components]]`, `ui.show` with a component, `ui.data`, `ui/event`,
    an `orrery/1` `$surface`) is refused at load, with the fix; ours move in this plan;
  - a client built from our libraries before this plan draws the new components only once rebuilt;
  - the three declared examples and their fixture are rewritten;
  - extensions that ask through `form`, such as providers' setup flows, are rewritten with standalone inputs.

### UX

| Check | Answer |
|---|---|
| What the person sees first | Nothing changes until an extension shows something. A mod's pane, band row or attached line carries its extension's label |
| Keys | None new. An input takes keys only while focused, never takes focus when it arrives, and gives it back on Esc (decision 0094 §2, kept) |
| Loading | A surface draws at once, its feed's `status` reading `loading`. Panes declared at startup draw their loading state before the extension is up (decision 0088 §5) |
| Failure | A refused file names the JSON path and the fix. A failed feed shows its `error` and keeps the last rows it had |
| Empty | A list draws its `empty` text; `Show` hides what has nothing to say |
| 80 and 40 columns | `Row` wraps; an attached line shortens rather than wraps; panes fold (decision 0087) |
| No colour | Tones are words and glyphs, as today |
| No flicker, jump or lost scroll | Data patches in place. An attached line appears under a finished tool row without moving what is above it |

**Against Claude Code's mods.** The same places (a pane, the band) and a reach into the host's own parts, but by
attaching under them rather than replacing them; no code runs in the client; any language; JSON rather than JavaScript.

### DX

- **Discoverable:** `orrery ext check <dir>` validates the JSON and prints the reach card. The catalog's `instructions`
  tell a model how to compose.
- **Obvious names:** A2UI's (`createSurface`, `@path`, `formatString`), and ours only where A2UI has none (`place`,
  `feeds`, `state`, `on`).
- **A mistake fails with the fix:** a bad file names the JSON path; an `orrery/1` key or call names its replacement and
  the docs page.
- **Declarative first:** a mod with no code is one line in `orrery.toml` and one JSON file.
- **An example and a fixture:** step 7 rewrites ci-watch and adds a PR-board mod.

## Steps

Order: prerequisites and paper, then the catalog and the binder (everything else stands on them), then the host,
the clients and the mods. Each step ends with its specs passing and its docs written. Test rules are in the root
`CLAUDE.md`: both modes, no paid API, one runner at a time, and only the specs touched.

### 0 · Paper, prerequisites and mockups

- [x] Decisions 0122, 0123 and 0124, proposed, and their rows in `vision.md` §5.
- [ ] The user validates this plan; the three decisions become accepted, and 0094's status says superseded.
- [ ] Fixes from the 2026-11-07 audit (`TODO.md`) this plan depends on: #5 (escape codes filtered out of drawn text,
      in ratatui and Ink), #7 (install asks for consent, which the reach card needs), #2 (command rules match `bash`,
      since rules never decide tool calls).
- [ ] Mockups, TUI first: `after.tool`, `after.message`, a stacked band with labels, the standalone inputs, the reach
      card. The fields of `/site` are settled with them.

### 1 · The catalog

- [ ] `orrery-proto`: the 33 components in PascalCase with their new props; `Show`, `CheckBox`, `ChoicePicker` and a
      standalone `TextField`; `form`, `custom`, `textarea` and `box` removed; the functions.
- [ ] A generator writes `catalog.json` from the types. A test checks it against A2UI's `catalog_definition.json`.
- [ ] The mod file's JSON Schema, generated beside it.

Size: about 2,000 lines generated, 300 for the generator; `catalog.rs` is 1,387 today.

### 2 · The binder

- [ ] `orrery-bind`: `@path` (relative inside templates), `@call` with the catalog's functions, `formatString`,
      children by id and templates, `Show`, inputs writing to the data model, action contexts. It gives the same bound
      `Node` tree, check and text form as today.
- [ ] The WebAssembly build and `@getorrery/bind` follow.
- [ ] `clients/conformance/binding/` (37 files) rewritten by a script. `@a2ui/web_core` checks the shared functions in
      tests.

Size: about 1,500 of its 1,948 lines rewritten.

### 3 · The host and the wire

- [ ] A2UI messages from an extension (`ui/a2ui`), from the agent's `ui.show`, and in tool results; each checked
      against the catalog, naming the path that failed.
- [ ] Surfaces stored at `/ui/surfaces/<owner>.<id>`, every change a `STATE_DELTA`; one owner per surface.
- [ ] Actions: the built-in events run by the host, the rest routed to the owner.
- [ ] `orrery-ext/2`, and the check that refuses a `/1` extension using what was removed, with the fix.

Size: about 400 of `facades/components.rs`'s 1,067 lines, plus the load check.

### 4 · The clients: ratatui, Ink and `@getorrery/chat` together

- [ ] Drawn from the bound tree; the kept components unchanged. `Show`; standalone inputs writing to the data model;
      actions sent as A2UI.
- [ ] The attach places and the labels; a pane's mods as tabs named after each mod; stacked places.
- [ ] Golden frames unchanged. New fixtures at 80 and 40 columns and without colour for the inputs, the attach places
      and the stacks; Ink matches ratatui's snapshots.

Size: about 1,500 new lines. The drawing code of the kept components (about 16,000 lines) is untouched.

### 5 · Mods: the declared file

- [ ] The `[surface.<id>] path` loader and the file's schema; a refused file names the JSON path.
- [ ] The feed runner (`http`, `file`), the state store per workspace, the rule engine (`on`), and `/settings`,
      `/host` and `/site`.
- [ ] The reach card, worked out from the files and shown at install.
- [ ] `[limits]` keys: feed bytes, rows, fetch rate, rules per extension.

Size: about 2,000 new lines.

### 6 · SDKs and our own producers

- [ ] The Rust builder emits A2UI; the Node types are generated from `catalog.json`.
- [ ] The 15 files in our extensions that build `orrery/1` nodes move to the builder: the providers' setup flows,
      `builtin`, `views-default`, `agents`, and the examples.

Size: about 400 lines, plus those 15 files.

### 7 · Examples, fixtures and docs

- [ ] ci-watch's examples and fixture move to `[surface.*]`. A new PR-board mod example: a feed, state, a rule and an
      attached line.
- [ ] The inputs of the catalog tests (`orrery-proto`, ratatui, Ink) and the 8 design inputs converted by the script.
- [ ] Docs: `extend/catalog.md`, `extend/components.md`, `extend/manifest.md`, a new mods page (places, the file,
      feeds, state, rules, events, limits), `reference/cli.md`, `reference/config-keys.md`. Then
      `node scripts/site/build-docs.mjs`.
- [ ] `design/`: the catalog boards renamed; each new part loses "not built".

### 8 · Checked in the running client

- [ ] Both modes: bare `orrery` driven through ConPTY; `orrery run -p`, `--json`, `serve` + `attach`.
- [ ] The PR-board mod in ratatui, Ink and the ADE's chat; a refused `/1` extension; a failing feed; 40 columns.

## Risks

- **A2UI moves fast.** v1.0 broke v0.9. We pin v1.0, and moving is a decision.
- **Agents that know only A2UI's basic catalog** draw nothing until the alias in decision 0123's open questions.
- **`/site` becomes a contract** that attached surfaces depend on.
- **Feeds are network calls on a timer:** rate limits, stale data, cost on metered APIs. They stop when nothing reads
  them, and their sizes and rates are `[limits]` keys.
- **Text from a feed is untrusted:** escape codes (audit #5), and prompt injection through `prompt.send`. A person
  presses the button, and the prompt is labelled as the extension's.
- **Two majors of the extension API** side by side until `/1` stops loading.
- **Size:** estimated at 8,000 to 9,000 lines by hand, plus scripted conversions.
