# Plan 42 · Components: the catalog, structures bound to data, your own client (decisions 0091–0095)

**Goal.** An extension shows something new without drawing it. In a TOML file with no process, or
from code in any language, it describes a structure of catalog components and the data bound
into it. Every first-party client draws it, the TUI first. A person who needs a component the
catalog lacks builds their own client from our ratatui or Ink library.
**Covers.** Decisions [0091](../decisions/0091-ui-ground-rules.md)–[0094](../decisions/0094-the-catalog-orrery-1.md).
Builds on plan 41: placements, the fallback order, the text form, `ui.show`, owner labels,
`resident`. Builds on AG-UI shared state (`STATE_SNAPSHOT`, `STATE_DELTA`).
**Format replaced.** [Plan 50](50-a2ui-surfaces-and-mods.md) (proposed) replaces `orrery/1` and its bindings with
A2UI v1.0 in our own catalog. The drawing code built here stays.

## Impact check

| | |
|---|---|
| **Levels** | UI: the catalog, the `component` node, binding, local view state. Extensions: `runtime = "none"`, `[[provides.components]]`, placements the host fills, `[provides.actions]`, `ui/data`, `ui/event`. Tools: the agent's `ui.show` takes `component` and `data`. Clients: ratatui and Ink become libraries |
| **Invariants** | 12 kept: no catalog component stands for `input`, `consent` or `trust`, and owner labels stay. 10 kept: everything is additive (a new node type, new state roots, new manifest keys); today's surfaces keep working |
| **Decisions amended** | 0088 §6 (reactive data), 0002 §2 (the `component` node, the catalog); `architecture.md` §6.1–§6.3 notes |
| **Decisions kept** | 0085 (an extension never draws), 0086 (fallback, then text), 0087 (placements), 0089 (resident), 0076 (labelled), 0077 (limits are config), 0082 (searchable tools), 0003 (a declared extension is a file) |

**UX check.**
- **What the person sees first:** a declared pane is drawn at once from its data's defaults, then
  from its data.
- **Waiting:** the placement's loading state (plan 41) until the first data arrives.
- **Failure:**
  - A structure that does not fit the catalog is refused at load, naming the JSON path and the
    component.
  - A data update that does not fit its schema is refused naming the path, and the last good data
    stays drawn.
  - An action whose owner is gone is refused with the fix (`/ext restart <id>`).
- **Empty:** every list, table and tree has an empty state.
- **80 and 40 columns, no colour:** every catalog component has 80, 40 and no-colour fixtures.
- **Keys:** F6 focuses a placed component (plan 41). Inside it, keys are settled by the design pass
  (W0.2) against the reserved keys of decision 0083.
- **Steadiness:** a data patch redraws only what it touched; the thread's scroll never moves.
- **Compared with:**
  - A2UI: the same catalog, data model and actions, but no terminal renderer.
  - Empryo's morphs: desktop only.
  - Claude Code mods: code that resolves a different element table per surface.

  Here the same declaration draws in every client, the TUI included, needs no code, and stays
  AG-UI.

**DX check.**
- **Discoverable:**
  - A "Show things: components" page, with both modes side by side.
  - A catalog reference.
  - `orrery ui preview <component> --data x.json --width 80` draws a structure headless, and
    writes a fixture with `--fixture`.
- **Mistakes fail loudly:** an unknown component, a bad prop, a pointer that never resolves (a
  warning in `preview`), data that misses its schema, an undeclared action.
- **Example and fixture:** `ci-watch` in both modes; `acme-client`, a person's own client with a
  Gantt chart and its fallback.
- **Declarative where it can be:** the TOML mode needs no code and no process.

## Constraints

- Decision 0091's rules, the TUI first.
- AG-UI at the centre: shared state, `STATE_DELTA`, JSON Pointer. Nothing goes beside it.
- Additive only (invariant 10). New props are camelCase.
- Every new call: `context-api.json` first, then the Rust SDK, `@getorrery/ext`, a binding test, a
  `docs-site/extend` page and a fixture (decision 0073).
- Visible changes move the mockups and every first-party client in this plan. The ADE gets a
  paired pull request.
- Both modes tested: the TUI through ConPTY at 80 and 40 columns; `run -p`, `--json`,
  `serve` + `attach`.
- No paid API: the fixture provider, or a local model.
- Builds go to the shared target (`node ~/.claude/scripts/cargo-shared-target.mjs --check`), with
  `-j 6`. Sub-agents own their files, compile their tests and never run them. No commits until
  the user reviews.

## Mockups to draw first (W0.2)

- **TUI:**
  - one board per catalog v1 component: its states at 80 and 40 columns, and without colour;
  - a composed example (the CI panel) in a pane and in the band;
  - focus and keys inside a component;
  - the empty, loading and refused states.
- **The web shell** (ADE agent view, Cloud web, phone): the same components, drawn with kouji-ui.
- **A person's own client:** the example client's Gantt chart, and its fallback in every other
  client.

## The catalog v1, component by component

The 32 component ids of `orrery/1` ([decision 0094](../decisions/0094-the-catalog-orrery-1.md)), in the
order they are built. The cheapest come first: nodes the host already draws, then layout and text.
**New** means a kind extensions do not have today; **widened** means an existing kind gains props;
**as is** means the kind is already drawn and only joins the catalog (fixtures at 80, 40 and no
colour, a text form, keys). Ticked per client as each lands. The research behind each row is
[research/catalog-gaps.md](../research/catalog-gaps.md).

| # | Component | Group | Status | What it needs | ratatui | Ink | Web |
|---|---|---|---|---|---|---|---|
| 1 | `button` | Inputs | new to extensions | the host's node opened to `ui.show`; one or a row; sends an action | [x] | [x] | [x] |
| 2 | `list` | Data | new to extensions | the host's node opened; bulleted, numbered or selectable; sends an action | [x] | [x] | [x] |
| 3 | `command` | Agent and dev | new to extensions | the host's node opened: a command, its output, its exit code | [x] | [x] | [x] |
| 4 | `collapsible` | Layout | new to extensions | the host's node opened; open or closed is local to each client | [x] | [x] | [x] |
| 5 | `row`, `column` | Layout | widened | `stack` by direction, plus `weight`, `gap`, `wrap`, `maxRows` | [x] | [x] | [x] |
| 6 | `box` | Layout | new | a titled border around children | [x] | [x] | [x] |
| 7 | `divider` | Layout | new | one line, with an optional label | [x] | [x] | [x] |
| 8 | `tabs` | Layout | new | several views in one place; the selected tab is local | [x] | [x] | [x] |
| 9 | `heading` | Text | new | levels that read without colour | [x] | [x] | [x] |
| 10 | `text` | Text | widened | inline `spans`: bold, dim, code, `kbd`, file reference, elapsed time | [x] | [x] | [x] |
| 11 | `badge` | Text | new | a status word with a tone and a glyph; also inside a table cell | [x] | [x] | [x] |
| 12 | `callout` | Text | new | info, warning, error, success, each with a glyph | [x] | [x] | [x] |
| 13 | `kv` | Text | new | key-value pairs that reflow at 40 columns | [x] | [x] | [x] |
| 14 | `link` | Text | new | opened through the host, which shows the real target | [x] | [x] | [x] |
| 15 | `code` | Text | new | line numbers, highlighted lines, a language hint | [x] | [x] | [x] |
| 16 | `markdown` | Text | as is | streaming, as today | [x] | [x] | [x] |
| 17 | `table` | Data | widened | `align`, column `priority` when narrow, a row `action`, `empty`, `loading` | [x] | [x] | [x] |
| 18 | `tree` | Data | widened | a selection action | [x] | [x] | [x] |
| 19 | `stream` | Data | widened | a `level` and a timestamp per line | [x] | [x] | [x] |
| 20 | `stat` | Data | new | a label, a value and a change | [x] | [x] | [x] |
| 21 | `files` | Agent and dev | new | changed files with status and `+/−`; choosing one shows its `diff` | [x] | [x] | [x] |
| 22 | `form` | Inputs | widened | `placeholder`, `pattern`, `error`; number `min`, `max`, `step`; choice `multi` and radio style; toggle style for `bool` | [x] | [x] | [x] |
| 23 | `textarea` | Inputs | new | several lines, submitted with the client's submit chord | [x] | [x] | [x] |
| 24 | `question` | Inputs | as is | confirm, or pick one | [x] | [x] | [x] |
| 25 | `progress` | Inputs | as is | a bar, or a spinner when the total is unknown | [x] | [x] | [x] |
| 26 | `task` | Data | as is | also drawn as a vertical pipeline | [x] | [x] | [x] |
| 27 | `chart` | Data | as is | the nine kinds of decision 0090 | [x] | [x] | [x] |
| 28 | `image`, `raster` | Media | as is | as decision 0090 | [x] | [x] | [x] |
| 29 | `diff` | Agent and dev | as is | one file per node | [x] | [x] | [x] |
| 30 | `custom` | Agent and dev | as is | the door for a type the catalog lacks (decision 0093) | [x] | [x] | [x] |

Every data kind takes `empty` and `loading`. Every input takes keys only while focused, never takes
focus when it arrives, and gives it back on Esc. `row` and `column`, and `image` and `raster`, share
a row, so the 30 rows hold all 32 ids.

## The catalog v2, next

Not built in this plan. Each needs its own row in a new decision before it is built, and most are a
prop on a v1 component first.

| Component | Why it waits |
|---|---|
| `grid` | a wrapping `row` covers it until a panel needs real columns |
| `menu` (an action list) | a selectable `list` covers it; a popup menu would need the overlay, which is Tier 1 |
| combobox, autocomplete | a filterable select covers it |
| pagination | a `page` prop on `table` and `list`, not a component |
| search, filter | a `filterable` prop on `list` and `table` |
| timeline | a `list` with a time column covers it |
| JSON inspector | `tree` covers it; a native one would only shrink the payload |
| slider | a number field with `min` and `max` covers it |
| date, time | rare in developer panels |
| breadcrumbs | not needed by any v1 panel |
| copy | an action on `code` and `kv` first, under a key the person presses |
| stack trace | `code` and file references first |
| steps, pipeline | `task` already draws it vertically |
| countdown, timer | a text span `elapsed` or `until`, so no patch per second |
| icon | glyph widths vary by terminal; badges and tones cover it |
| QR code | pairing is the host's own flow |
| shortcut tiles | links in a `list` |
| PR or issue card, test results | compositions of v1 parts, documented as examples; a dedicated component only if every extension rebuilds them |
| calendar, rating, cascade select, tree select, kanban | later: no agent use found yet, or no drag in a terminal |

## Waves

### Wave 0 · Paper and design
- [x] **W0.1 Decisions** 0091–0094; `vision.md` (the UI level, the index); `architecture.md` §6.1–
  §6.3 notes; `CLAUDE.md` points UI work at decision 0091.
- [x] **W0.2 Design pass** (TUI boards for batch 1 drawn: 22–26 widened, 33 box, 34 divider, 35 tabs, 36 ci-watch, H2-38 keys, H2-39 states; web shell, phone and own-client boards still to draw). Settled 2026-10-31 (the user delegated it): Esc on a focused pane or band row dismisses it (decision 0088), but first leaves an inner mode (typing, an open choice list); F6 / Shift+F6 cycle focus prompt → panes and band → prompt; while a component has focus the host uses Tab / Shift+Tab to move between its controls, and Shift+Tab switches mode only from the prompt; a panel in the band shows 3 rows, then `+N more`; a pane is 25% wide and folds as plan 41 settled — the catalog v1 boards (TUI first, then web and phone); keys inside a
  focused component (Enter, Space and Tab against decision 0083's reserved keys); the empty,
  loading and refused states.
- [x] **W0.3 Ink's status** (settled 2026-11-01: [decision 0096](../decisions/0096-ink-moves-with-ratatui.md), first-party and synced with ratatui) — held to the full catalog, or a reference client that falls back
  (decision 0091's open question), decided with the cost measured in W4.1.

### Wave 1 · Contracts
- [x] **W1.1 Proto** (`orrery_proto::catalog`; `CORE_IDS` gains the new ids in W3.1, when `orrery-cells` draws them; binding forms live in `orrery-bind` as JSON, not proto types) — `orrery-proto`:
  - catalog v1 ids and props schemas (camelCase, schemars), per decision 0094;
  - the `component` node;
  - the structure and the binding forms of decision 0092, as types;
  - the `/ui/components` and `/data` roots;
  - one catalog list, shared with `orrery-ext-api`;
  - typegen.
- [x] **W1.2 The Rust binder** (`bind_checked`, `check_bound`, `text`; 35 fixtures) — a new crate, `orrery-bind` (it depends on `orrery-proto` alone,
  so the host and ratatui share it):
  - bind a structure to its data;
  - check a structure against the catalog, and data against its schema;
  - give the text form.
  Exhaustive tests. Binding fixtures (structure + data → bound tree) in
  `clients/conformance/binding/`.
- [x] **W1.3 Wire and manifest**  — `orrery-ext-api`:
  - `runtime = "none"`;
  - `[[provides.components]]`;
  - `component` and `data` on `[[provides.placements]]`;
  - `[provides.actions.<name>]` (`send`, `command`);
  - `ui/data` (`set`, `patch`) and `ui/event`;
  - `ui.show` gains `component`, `data` and `structure`.
  `harness/protocol/context-api.json`.
- [x] **W1.4 Config and policy** (`componentBytes`, `dataBytes`, `dataUpdatesPerSec`; the `read` check is in the manifest; action grants are enforced in W2.3) — `[limits]` keys for structure size, data size and updates per
  second. A declared `file` source needs `read`. Declared actions run under the extension's own
  grants for sending input and running commands.

- [x] **W1.5 One binder** (decision 0095) — `orrery-bind` built to WebAssembly (wasm-bindgen) and
  published as `@getorrery/bind`, replacing the TypeScript port; the binding fixtures run against the
  WebAssembly build; Ink and the web shell load it before the first component is drawn.

### Wave 2 · Host
- [x] **W2.1 Data store** (`orrery-harness/src/facades/components.rs`; size, then schema, then bind; `Event::Data` carries `/data`) — one per instance:
  - `set` (diffed into the smallest patch) and `patch`;
  - checked against the schema;
  - coalesced for the session log, and restored on resume;
  - the text form for headless output and `session/read`.
- [x] **W2.2 Declared extensions** (`orrery-harness/src/declared.rs`; files polled every 1s, a `shortcut:` until a shared watcher exists) — load `runtime = "none"` manifests with no process. File data
  sources are watched, re-read and debounced. Host values: `$session`, `$cost`, `$git`, `$tasks`.
- [x] **W2.3 Actions** (an intent on a component the agent showed becomes a hidden note for the model; `command` reaches extension commands only, not CLI built-ins like `/theme`) — `ui.intent` on a component node goes to the declared action, or to its
  owner as `ui/event`. Labelled; refused with the fix when the owner is gone.
- [x] **W2.4 The agent** (no `ui.data` for the agent: it re-shows with the same id) — `ui.show` with `component` and `data`; the catalog's schema in the
  searchable description.
- [x] **W2.5 AG-UI** — structures and data in `STATE_SNAPSHOT`, changes as `STATE_DELTA`;
  `orrery.placed` carries `component`, `data` and the text form.
- [x] **W2.6 SDKs** (Rust `component`/`structure`, `ui_data(id).set/patch`, `on_ui_event`; Node `ui.show`, `ui.data(id)`, `ui.onEvent`; docs in `extend/placements.md`) — the Rust SDK and `@getorrery/ext`: `ui.data(id).set/patch`, action handlers,
  a typed structure builder.

### Wave 3 · The TUI first
- [x] **W3.1 Catalog v1 in ratatui** (all 32 ids, with snapshots at 80, 40 and no colour, and conformance fixtures) — `orrery-cells` and the ratatui client, in the order of the
  catalog table above, ticking its ratatui column. Each component has its props fixture, 80, 40 and no-colour snapshots, its text form and
  its keys.
- [x] **W3.2 Binding in ratatui** — the Rust binder, local view state (scroll, focus, expanded,
  the selected tab, text being typed), keys inside components, actions sent as `ui.intent`.
- [x] **W3.3 ratatui as a library** — `orrery-client-ratatui` splits into a library and a thin
  binary, with a component registry by element id and `Client::builder().component(...)`;
  `orrery client new --from ratatui`.
- [x] **W3.4 Proof in the TUI** — ConPTY at 80 and 40 columns, `ci-watch` in both modes.

### Wave 4 · The other first-party clients
- [x] **W4.1 Ink** — the catalog (the table's Ink column), `@getorrery/bind` (the WebAssembly build of `orrery-bind`, decision 0095), the library and
  `createClient({ components })`, `orrery client new --from ink`. Measure the cost for W0.3.
- [x] **W4.2 The web shell** — `@getorrery/chat`: the catalog (the table's Web column) with kouji-ui and `@getorrery/bind` (decision 0095), not a TypeScript
  binder. A component kouji-ui lacks goes to the user first (`CLAUDE.md`, "kouji-ui everywhere"). Settled 2026-10-31: `kv` and `code` have no kouji-ui component and the user chose to draw them in `@getorrery/chat` itself, with no kouji-ui release.
- [x] **W4.3 Conformance** — a fixture per catalog component and per binding form, run by every
  first-party client and by `extensions/examples/node-client`.
- [x] **W4.4 ADE** (draft: kouji-dev/orrery-ade#1; the ADE start bundle is 3.69 MB against its 2.5 MB budget, the inlined WebAssembly binder is the suspect: load it lazily) — the paired pull request in `kouji-dev/orrery-ade`, opened as a draft (the user, 2026-10-31).

### Wave 5 · Docs, examples, proof
- [x] **W5.1 Docs** — each page with its Limits; then `node scripts/site/build-docs.mjs`:
  - "Show things: components" (both modes);
  - a catalog reference (every component: props, keys, text form, Limits);
  - "Build your own client";
  - the manifest page (`[[provides.components]]`, actions, `runtime = "none"`);
  - `config-keys.md` (the new `[limits]` keys);
  - `cli.md` (`orrery ui preview`, `orrery client new`).
- [x] **W5.2 Examples** — `ci-watch` as a TOML-only extension and as code; `acme-client`, a
  ratatui client with a Gantt chart and its fallback.
- [x] **W5.3 Proof:**
  - ConPTY at 80 and 40 columns: a declared pane fed from a file, a code pane updated by hooks, a
    button action reaching the extension;
  - `run -p --json`: data deltas under `/data`;
  - `serve` + `attach`: the TUI and Cloud web drawing the same component at once;
  - a client without the catalog drawing the text forms.
- [x] **W5.4 Mockups** — the boards lose their "not built" mark as each part ships.

## Audit 2026-10-31: agreed vs built

A read of the code against decisions 0091–0095 and this plan. Each line is closed before the plan
is done; a deviation is either fixed or settled by the user.

- [x] **Boards before code:** TUI boards for heading, text spans, badge, callout, kv, link, code (built
  without one) and for rows 17–30; the own-client Gantt board; a band composition.
- [x] **Refusal texts match their boards:** owner gone says `/ext restart <id>` (code says
  "/extensions"); a refused update shows the data's age ("from 14s ago", kept: no time zone,
  shorter at 40 columns) and the owner line; board H2-39 follows.
- [x] **`each` and table rows:** `each` (the per-item template of a bound list) is written in the
  catalog reference; a table row may carry a `key`, sent as `value` (decision 0092 §6: the value
  names the item), else its index.
- [x] **`empty` and `loading` on `stat` and `task`** (decision 0094 §2: every data kind).
- [x] **Load-time checks for declared extensions:** an action a structure names but the manifest
  lacks, and a structure that fails its check, are refused at load and shown to the person, not
  only logged.
- [x] **The host binds with `bind_checked`** (one path: check, bind, typed check).
- [x] **`CORE_IDS` and the clients' `draws`:** rows 17–30's new ids (`stat`, `files`,
  `textarea`) join; Ink's `orrery.toml` lists what Ink draws; core holds what every first-party
  client draws by the end of W4.
- [x] **Typing in the TUI:** ratatui hands keys to a component that is typing and maps its submit
  chord; a form's `pattern` is checked.
- [x] **Ink:** a focused `link` opens through the host; rows 17–30.
- [x] **SDKs (W2.6):** a typed structure builder in both SDKs, not raw JSON only.
- [x] **Docs:** `extend/manifest.md` gains `runtime = "none"`, `[[provides.components]]`,
  `[provides.actions]`, placement `component`/`data`; a page for declared mode with the host
  values' shapes (`$session`, `$cost`, `$git`, `$tasks`); the catalog reference; the stale line in
  `automate/wire.md` about the agent's intents; `vision.md`'s plan 42 state.
- [x] **`orrery ui preview`** (the DX check promised it): built, in `reference/cli.md`.
- [x] **A structure file that fails to parse** shows the JSON error and its line, not "could not be read".
- [x] **An extension shows only its own components** (`<ext>.<name>` from another extension is refused with the fix); the agent shows its own or inline ones.
- [x] **Declared actions carry the value:** `${value}` in `send` and `command` is replaced by the action value (the row key, the path, the form as JSON), never through a shell.
- [x] **Drawing fixes from the boards (TUI and Ink together):** a `badge` row wraps at 40 columns (fixture and default); wrapped `text` lines do not indent under the first span; a `stat` change carries ▲/▼ so its tone survives no colour; `stream` timestamps are local time `HH:MM:SS`; a component in the band shows its first 3 bound rows then `+N more`, as settled in W0.2.
- [x] **Web shell:** rows 17–30; a `row`'s `maxRows` with `+N more` and a `column` counting lines; a band row shows the component's first 3 rows (not the first line of its text form); `file` spans open through the host; a row of buttons is `KjButtonGroup` (board ADE-16); the refusal's fix says `/ext restart <id>`, as the TUI and board H2-39 do (fixed).
- [x] **Own components in the TUI:** a custom component keeps its colours in the full screen and is drawn at its own width inside a `box` or `row` (a draw hook in `cells/src/catalog.rs`).
- [x] **One `pattern` check:** a form field's `pattern` is checked by `orrery-bind` (`regex-lite`, to keep the WebAssembly small), exported in the WebAssembly build, so ratatui, Ink and the web shell agree (decision 0095).
- [x] **Ink draws an `image`** where the terminal can, as ratatui does; elsewhere its alt text.
- [x] **kouji-ui `KjTree` and `KjStat`** (the user, 2026-10-31): a minor release; then the web shell draws `tree` and `stat` with them. `stream` and `diff` stay in Orrery (dev-tool specific; `diff` is `@getorrery/surface`'s).
- [x] **Own components in Ink:** keep their colours in the full screen and draw on the first frame (not the fallback until the next tick); the Ink example declares its own id (`acme-ink.gantt`) so both examples install side by side.
- [x] **Own components inline in Ink:** a registered component shown in the thread draws natively (a draw hook in `@getorrery/cells`' TypeScript renderer, as `cells/src/catalog.rs` has), not its fallback.
- [x] **Found while proving (predates plan 42):** a `timer/set` sent during `ext/load` can be refused ("timer/* is not wired"): timers are wired after extensions load. Hold early timer calls as early `ui/*` calls are held, or wire timers first.
- [x] **Both modes, through the binary:** ConPTY at 80 and 40, `run -p --json` with data deltas, a
  declared pane through the binary.

## Risks

- **Binder drift** between Rust and TypeScript: the shared binding fixtures are the gate.
- **Catalog creep:** each new component is a decision row and three implementations. v2 waits
  for v1 to ship.
- **Expression creep:** the binding forms stay those of decision 0092; anything more is code.
- **Keys:** a component's keys against the reserved keys of decision 0083, settled in W0.2
  before W3.2.
- **Log growth** from frequent data updates: coalesced and capped by `[limits]`.
- **Library stability:** semver, a changelog, and the example client built in CI.
- **Host values:** `$session`, `$cost`, `$git` and `$tasks` carry no secrets, and they are listed
  in the docs.
- **Ink's cost:** measured in W4.1, decided in W0.3.

## Done when

- Every box above is ticked and the specs each wave wrote pass.
- `ci-watch` works in both modes in ratatui, Ink and the web shell, and in `run -p --json`.
- A person's own client draws a custom component, and every other client draws its fallback.
- `node scripts/site/build-docs.mjs` passes.

## State

2026-11-01: built, uncommitted, for the user's review. All 32 ids are drawn by ratatui, Ink and the
web shell; both declaration modes, the agent, the SDKs, `orrery ui preview` and own clients (ratatui
and Ink) are in; the ConPTY proofs pass at 120, 80 and 40 columns and without colour.

Open:
the timer race found while proving (it predates this plan).
