# Plan 50 · A2UI surfaces, our catalog, and mods

**Status.** Written 2026-11-07. Build started 2026-11-07 on the user's word ("start implementing those"); steps 1–8 are built and checked by tests, uncommitted (2026-11-08); what is left is listed unticked below. The three decisions were accepted on 2026-11-08.
**Goal.** Everything that is not the host's own UI is A2UI v1.0 in our own catalog. An extension or the agent shows it,
one JSON file declares it, a mod places it in the host's places or under its parts, and every first-party client draws
it, the TUI first. `orrery/1` goes.
**Covers.** Decisions [0122](../decisions/0122-a2ui-is-the-ui-format.md),
[0123](../decisions/0123-our-catalog-in-a2ui-format.md),
[0124](../decisions/0124-mods-a-surface-is-one-json-file.md).
**Replaces.** The format half of [plan 42](42-components-and-the-catalog.md). Its drawing code stays.
**Mockups.** To draw in step 0: a pane holding several mods as tabs, `after.tool`, `after.message`, a stacked band with labels, the standalone inputs
(`TextField`, `CheckBox`, `ChoicePicker`) and the reach card of a declared mod. Each says "not built · plan 50".
Drawn so far on one page, `design/harness/harness-components.dc.html#mods`: every mod running in the ADE, the TUI (120, 80 and 40 columns)
and the phone, each beside its file and the A2UI messages it sends, from the design system's classes plus two it gained
for this (`.o-band`, `.o-attached`), and "Installing a mod" (the reach card in the install's question, TUI and
ADE). The standalone inputs are still to draw.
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
- [x] The user validates this plan (2026-11-08): the three decisions are accepted, and 0094's status says superseded.
- [x] Fixes from the 2026-11-07 audit (`TODO.md`) this plan depends on (2026-11-08): #5 (escape codes filtered out
      of drawn text, in ratatui and Ink: `printable`), #7 (install asks for consent and shows the reach card; the answers are
      kept as `[extensions.<id>] granted` and a load grants nothing else; a copy of one of Orrery's own names from
      another source is refused unless `--force`, then loads as a third party's; an update of ours keeps the old
      answers), #2 (command rules match the line
      `bash` runs, chained lines included).
- [x] Mockups, TUI first, on `design/harness/harness-components.dc.html#mods`: `after.tool`, `after.message`, a stacked band with labels,
      the standalone inputs (the TUI frame is ratatui's snapshot) and the reach card in "Installing a mod". The fields
      of `/site` are settled in `extend/mods.md`.

### 1 · The catalog

- [x] `orrery-proto`: the 33 components in PascalCase (`CATALOG_IDS`), the functions (`FUNCTIONS`), A2UI's
      messages (`a2ui.rs`), the bound `textfield`, `checkbox` and `choicepicker`; `form` and `textarea` removed.
      `Show` is the binder's (it never reaches a client); `custom` stays as the bound form of a component outside
      the catalog, and `box` as `Card`'s bound kind, so no drawing code changed.
- [x] A generator writes the catalog from the types (`orrery_bind::catalog::definition`, written by
      `cargo xtask typegen` to `harness/protocol/a2ui-catalog.json`). Its test checks the catalog's shape (33
      components, sender's prop names, no dangling `$ref`). Since 2026-11-08 A2UI's own TypeScript library
      (`@a2ui/web_core` 0.15, v1.0) checks it in `@getorrery/bind` (`test/a2ui-spec.test.ts`): it loads as a v1.0
      catalog (`Catalog.fromJson`), every component and function passes A2UI's definitions (the functions were
      in the wrong shape until then), and every surface we ship passes its message schema and `PayloadValidator`.
      TypeScript takes A2UI's types from that library (`@getorrery/ext`); Rust keeps its own, checked this way.
      The host's `action` messages now carry the `timestamp` v1.0 requires.
- [x] The mod file's JSON Schema, generated beside it (`a2ui-mod.schema.json`, from `orrery_proto::mods`).

### 2 · The binder

- [x] `orrery-bind` rewritten around A2UI: `@path` (relative inside templates), `@call` with the catalog's
      functions, `formatString`, children by id and templates, value templates (`{path, template}`) for list props,
      `Show`, inputs carrying their data path, `action()` resolving a press's context. Same bound `Node`, check and
      text form.
- [x] The WebAssembly surface and `@getorrery/bind` follow (`action`, `catalog`).
- [x] `clients/conformance/binding/` rewritten by a one-off script (32 fixtures, with `press`). Each passes
      `@a2ui/web_core`'s schema and validator (above); the shared functions' results are not cross-checked against
      its implementations.

### 3 · The host and the wire

- [x] `ui/a2ui` from an extension, `ui.show` with `a2ui` or `declared` from the agent and code; each checked
      against the catalog, naming the path that failed. (`$surface` in tool results is still the surface library.)
- [x] Surfaces stored per `(owner, id)`, every change a `STATE_DELTA`; one owner per surface. In state they sit as
      two halves, `/ui/components/<owner>#<id>` and `/data/<owner>/<id>`, not one `/ui/surfaces/<owner>.<id>`
      object (decision 0122 §3): the clients already bind from those two places.
- [x] Actions: the host's events run by the host (`state.*`, `prompt.stage`, `prompt.send`, `notify`, `feed.refresh`,
      `surface.*`), the rest routed to the owner as a `ui/a2ui` action.
- [x] `orrery-ext/2`, and the load check refusing a `/1` manifest that uses what was removed, with the fix; `ui.show`
      with `component` or `structure` is refused on the wire the same way.

### 4 · The clients: ratatui, Ink and `@getorrery/chat` together

- [x] Drawn from the bound tree; the kept components unchanged. Standalone inputs writing to the data model
      (laid over it before binding); presses resolved in the client and sent as A2UI.
- [x] The attach places (`after.tool`, `after.message`) and a pane's mods as tabs in ratatui, Ink and
      `@getorrery/chat` (the chat's added 2026-11-08; the `/site` builders are shared from `@getorrery/cells`);
      staged text in all three.
- [x] Golden frames: the catalog snapshots gain `textfield`, `checkbox`, `choicepicker` (no kept component's frame
      changed); Ink matches ratatui's frame for frame (`clients/ink/test/catalog.test.tsx`).
- [x] Tests for the new client behaviour: pane tabs, staged text and `after.tool` in ratatui (`tests/mods.rs`) and
      Ink (`test/placements.test.tsx`); staged text in `@getorrery/chat` (`test/chat.spec.ts`).

### 5 · Mods: the declared file

- [x] The `[surface.<id>] path` loader and the file's schema; a refused file names the JSON path.
- [x] The feed runner (`http`, `file`), the state store per workspace, the rule engine (`on`), and `/settings`,
      `/host` and `/site`. `turn.start` and `turn.end` rules run in the kernel's own chain, so `run -p` runs its
      `turn.end` too (found by the step 8 test; they ran late off the bus before).
- [x] The reach card, worked out from the files, printed by `orrery install` and `orrery ui preview`, and shown in
      the install's consent: `orrery install` at a terminal asks `Install it? [y/N]` before placing or starting
      anything, `/extensions` lists the cards in its batch consent, and without a yes the program is not started at
      install (2026-11-08, audit #7; the answers are kept and applied at load, see step 0).
- [x] `[limits]` keys: `feedBytes`, `feedRows`, `feedEverySecs`, `rulesPerExtension`.

### 6 · SDKs and our own producers

- [x] The Rust builder (`orrery_ext_sdk::catalog::Surface`) and the Node builder (`a2ui`) emit A2UI. The Node types
      are written from the catalog, not generated.
- [x] No extension of ours builds `orrery/1` any more (checked 2026-11-08: no `[[provides.components]]`, `ui.data`,
      `ui/event` or component structure left; the examples are A2UI). Tool results (`git`, `lsp`, `builtin`) keep the
      surface library, as step 3 says.
- [x] Secrets in A2UI ([decision 0127](../decisions/0127-a-secret-in-a-surface.md), 2026-11-08, the user: "do it now"):
      a `TextField` marked `metadata.extensions.dev_getorrery.secret` is drawn masked in ratatui, Ink and the chat,
      stays in the client until a press, and that press goes to the surface's owner only; the host refuses its own
      events from it, a mod with no process and the agent cannot show one. Providers' setup flows keep `Form`:
      moving them changes what scripts and released clients send, decision 0127's open question.

### 7 · Examples, fixtures and docs

- [x] ci-watch's examples and fixture move to A2UI (`ci-watch-toml` and `ci-watch-declared` are mods). A new
      PR-board mod example: a feed, state, a rule and an attached line.
- [x] The inputs of the catalog tests (`orrery-proto`, ratatui, Ink, cells) and the conformance scenarios
      converted by a script; the design props gain `textfield`, `checkbox`, `choicepicker`.
- [x] Docs: `extend/catalog.md`, `extend/components.md`, `extend/manifest.md`, `extend/placements.md`, the new
      `extend/mods.md`, `reference/cli.md`, `reference/config-keys.md`, `automate/wire.md`; the docs build.
- [x] `design/`: the genui page says what is built.

### 8 · Checked in the running client

- [x] Interactive, bare `orrery` through ConPTY: `tests/conpty/components.py` (25 checks: the file-fed mod and the
      code-mode one, F6 and keys, Esc, 80 and 40 columns, the band, NO_COLOR) and `tests/conpty/placements.py`
      (35 checks at 120, 80 and 40: the agent's surface as a second tab, `/ui move`, a crash and `/ext restart`).
- [x] Non-interactive: `run -p --json` (`tests/components.rs`: the declared mod's text form and `/data` deltas, a
      feed that fails saying why, a `turn.end` rule's `state.inc` kept for the workspace) and `serve` + `attach`
      (the code-mode example's action and data).
- [x] A refused `/1` extension (`orrery ext test` names the key, its replacement and the docs, exit 2); the reach
      card at `orrery install` and `orrery ui preview`.
- [x] The PR-board mod drawn live, against the real GitHub API (2026-11-08): `tests/conpty/pr_board.py` in ratatui
      and Ink (29 checks: the install's consent and its reach card, 20 live rows, the exit-code line under a real
      `bash` row, Review sending a prompt as `pr-board`'s, Mark reviewed kept for the next session, `run -p --json`),
      and `@getorrery/chat` over `orrery serve` (`clients/chat-angular/test/live.spec.ts`, the same steps). Found and
      fixed on the way: the repository is a setting (`${/settings/repo}` in a feed URL), `/site/exit` reads the
      failure's `exit-<n>` (real commands print no `exit` line), and a `prompt.send` button needs `run.send` in the
      manifest, as `run/send` does. And inside the ADE app itself (2026-11-08): the ADE worktree linked to this
      branch's packages with `pnpm ade:link`, driven over CDP on a sandbox `ORRERY_HOME` with the fixture provider.
      The PR board's live rows in the right pane, the rule's notification, `Exit code ok · exit 0 · 0.2s` under a
      real `bash` row, Review's prompt labelled `pr-board`, and `20 open · 1 reviewed`.

## Show and hide each pane; PR board and Standup as the mockups draw them (built 2026-11-08)

The user asked on 2026-11-08 to show and hide each pane, and for the PR board and Standup to look as the mockups
draw them, as two tabs in the right pane. The mockup is `design/genui`, "Showing and hiding panes".

- [x] `@getorrery/chat` (the ADE, Cloud web): `Left pane · N` and `Right pane · N` beside the model, for the
      session; a hidden pane gives its width to the thread, keeps its mods running and comes back on its tab.
- [x] ratatui and Ink in the same change (decision 0096): `ctrl+p` lists the panes (`orrery_cells::placed::panes_list`,
      cells-ts `panesList`); `space` shows or hides one, `↑↓` move, `esc` closes.
- [x] Session only, never a config key (the user's answer); `/ui hide` stays the way to hide one mod for good.
- [x] `examples/pr-board`: `pr_board.json` (stats, filter, state badge, Review and Open) and `standup.json`
      (today's note, Draft, the last days), as the mockups. Feeds stay GET (decision 0124): no per-PR CI or size.
- [x] Host: a `.md` file feed is a note with its sections; `newest: true`; `prompt.send` takes `inc`;
      `formatRelative` and `formatDate` read an RFC 3339 date.
- [x] Proven: unit tests, `ui_preview`, ConPTY `pr_board.py` (ratatui and Ink, live GitHub), the real ADE.
- [x] The phone look of `@getorrery/chat` (Cloud web on a phone): PR board and Standup a chip each, each opening its
      own sheet, no pane toggle (a phone shows a pane only when tapped); attached lines as on a desktop. Tested in
      `placements.spec.ts` and `catalog.spec.ts`. The native phone app is not built (plan 06): mockups only.
- [x] Open on a row opens that row's bound link only; checked in the real ADE (the press the chat sends) and in
      `facades::components` tests.
- [x] Docs: `extend/mods.md`, `extend/catalog.md`, `use/tui.md`, `ade/agent-mode.md`, the example's README.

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
