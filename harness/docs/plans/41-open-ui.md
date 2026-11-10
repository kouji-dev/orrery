# Plan 41 · The open UI: placements, fallback, chart, raster, image (decisions 0085–0090)

**Goal.** The person, an extension (in any language) and the agent can put something on the
screen and choose where: in the thread, in a pane beside it, in the band above the input, or in
the status line. It is drawn by whichever client is in use (the TUI, the ADE, the Cloud web
chat, the phone) with that client's own elements. Anything a client cannot draw falls back to
its sender's fallback, then to a text form that is the same everywhere.
**Covers.** Decisions [0085](../decisions/0085-the-client-draws-extensions-place.md)–[0090](../decisions/0090-chart-raster-and-image.md).
Builds on what exists: `Surface` (ids, replace in place, `custom` with a fallback), `Placement`
and the view bindings (`orrery-ext-api/src/view.rs`), `ui/surface`, `ui.status`, the policy
grammar, the supervisor's `idle_after`, `orrery-anim`'s encoders.

## Impact check

| | |
|---|---|
| **Levels** | UI (placements, chrome options, new kinds); Extensions (`ui/show`, `ui/hide`, `resident`, `[[provides.placements]]`); Permissions (`ui(<placement>)`); Tools (core `ui.show`, `ui.hide`, searchable) |
| **Invariants** | 12 reworded by decision 0087 (configurable chrome; `input`, `consent`, `trust` the host's alone). 10 kept: every manifest change is additive; panes and the band are new shapes of `layout` and `dock`, not new required ids. 2 and 9 untouched |
| **Decisions amended** | 0002 §2 and §5, 0039 §1–§3, 0042's open question, 0066 §2, 0083; `architecture.md` §6.1, §6.2, §6.3, §6.7 |
| **Decisions kept** | 0003 (the person's `/ui` writes config; runtime placements are session content), 0025 (replace by id), 0050 (image limits), 0071 (default placements drawn before extensions are up), 0076 (labels), 0082 (searchable tools) |

**UX check.**
- **What the person sees first:** a pane or band row is drawn the moment the screen is, in its
  loading state, from the manifest's default placements (decision 0071), so nothing pops in.
- **Waiting:** loading rows and a spinner, in the owner's name.
- **Failure:** `stopped`, dimmed, with the fix (`/ext restart <id>`). A refused placement names
  the rule that refused it (`/permissions`).
- **Empty:** a placement with nothing in it is not drawn; the input sits where it always does.
- **80 and 40 columns:** a pane folds into one band row at narrow widths (the widths are the
  design pass's).
- **No colour:** glyphs and labels carry every state.
- **Steadiness:** a placed surface never moves the thread's scroll position; panes and band
  rows replace in place.
- **Compared with Claude Code mods** (`Pane`, `AbovePrompt`, status, toast): the same places,
  but in any language, in every client, callable by the agent, and reproducible from config.

**DX check.**
- **Discoverable:** `ctx.ui.show` beside `ctx.ui.status` on the "Tell the person" page, and a
  new "Show things: placements" page.
- **Mistakes fail loudly:** a fallback naming an id that is not core, a surface failing its
  element's schema (with the path), a denied placement (with the rule), and a reserved element
  (`input`, `consent`, `trust`) are each refused with the fix in the message.
- **Example and fixture:** `extensions/examples/ci-watch`, written in Python over raw JSON-RPC
  to prove that any language works; a conformance fixture per placement and per new kind.
- **Declarative where it can be:** default placements and view bindings in the manifest; config
  moves them.

## Constraints

- Names exactly as the decisions spell them: placements `inline`, `footer`, `band`,
  `pane.left`, `pane.right`, `hidden`; calls `ui.show` and `ui.hide`; rule `ui(<placement>)`.
- Additive only (invariant 10): new fields are `Option` or `#[serde(default)]`; `renderers`
  stays accepted and unused.
- Defaults cost nothing: with nothing placed, no new node, round trip or token.
- Every new call: `context-api.json` first, then the Rust SDK, `@getorrery/ext`, a binding test, a
  `docs-site/extend` page and a fixture (decision 0073).
- Visible changes move the mockups and every client in the same wave: ratatui, Ink, the ADE
  (a paired pull request in `kouji-dev/orrery-ade`), `@getorrery/chat` (Cloud web and phone).
- Both modes: each feature has a test in the TUI (ConPTY, 80 and 40 columns) and in
  `orrery run -p --json` and `serve` + `attach`, or says why a mode refuses.
- No paid API: the fixture provider, or a local model.
- Builds go to the shared target (`node ~/.claude/scripts/cargo-shared-target.mjs --check`), with
  `-j 6`. Sub-agents own their files, compile their tests and never run them; the main agent runs
  the tests at the end of each wave, one runner at a time. No commits until the user reviews.

## Mockups drawn ahead of the build

Designed 2026-10-31 and not built yet. Each board says so; built means its board loses the mark.

- TUI: `H1-Chrome-31-pane`, `H1-Chrome-32-band`, `H1-Content-28-chart`, `H1-Content-29-raster`,
  `H1-Content-30-image`, `H2-Feedback-37-placements` (`/ui`), `HS-Screen-panes`,
  `HS-Screen-panes-narrow`. Their defs are in `design/harness/shared/tui-sheet-next.js`, kept out of the
  conformance source until built.
- Chat specs: `ADE-15-placements`, `Cloud-04-placements`, `Phone-02-placements`.
- The apps: a `placements` start state in `App-00-Agent-mode-prototype`, `CloudApp-00-Prototype`
  and `PhoneApp-00-Prototype` (plus `placements-sheet` on the phone), shown by `App-11-Placements`,
  `CloudApp-16-Placements`, `PhoneApp-16-Placements` and `PhoneApp-17-Placements-sheet`. The
  default flows are unchanged.
- `H1-Content-27-custom` updated: the fallback is optional, and with none the props show as text.

## Waves

### Wave 0 · Paper and design
- [x] **W0.1 Decisions** 0085–0090; `vision.md` (invariant 12, the UI level, the index);
  `architecture.md` §6.1, §6.2, §6.3, §6.7 notes.
- [x] **W0.2 Design pass** — settled by the user 2026-10-31, as the boards proposed: a pane is
  25% of the width, and folds into one band row when it would be under 18 columns or the thread
  under 40; the band shows at most 3 rows, then `+N more`; a raster is at most 64×32 cells;
  `/ui` keys `m` (move), `h` (hide), `s` (save as config); `F6` moves focus into a pane
  (`Esc`, `^C`, `^D`, `Enter` and `Tab` stay reserved); the agent and extensions are allowed
  `ui(*)` by default.
- [ ] **W0.3 Design follow-ups** — the older `H1`/`H2`/`HS` boards still type box glyphs, which
  the web JetBrains Mono lacks, so their borders misalign: re-bake them with
  `design/tools/harness/bake.mjs`. Chart colours become shared tokens (today the palette lives in
  `Cloud-04` and `Phone-02` only). `<orr-session>` (`design/design-system/components/bundle.js`, its `sessions.js` part) gets a slot for
  a custom thread item; `App-00` re-inserts its chart card after each repaint until then.

### Wave 1 · Contracts
- [x] **W1.1 Proto** — `orrery-proto`: `Custom.fallback` optional; `chart`, `raster`, `image`;
  `layout` pane regions, `dock` band rows, placed surfaces with owner and `stopped`. One element
  list shared by `orrery-proto` and `orrery-ext-api` (today `TIER1_ELEMENTS` names `agentview`
  and `TIER_1` does not, so an extension may declare an element called `agentview`; `CORE`
  lacks `agents`, `tasks`, `agentview` and `extensions`). Typegen.
- [x] **W1.2 Wire and manifest** — `orrery-ext-api`: `Placement` values; `ui/show`, `ui/hide`;
  `[[provides.placements]]`; `[extension] resident`; `renderers` load note.
  `harness/protocol/context-api.json`.
- [x] **W1.3 Policy and config** — `orrery-policy`: the `ui(<placement>)` rule kind.
  `orrery-config`: `[ui.placements."<id>"]`, `[ui.<element>]`, `[views."<event>"]`,
  `[extensions.<id>] resident`; `docs-site/reference/config-keys.md`.

### Wave 2 · Host
- [x] **W2.1 View** — `orrery-cli` `view.rs` and `session.rs`: placed surfaces per session,
  unsealed; stacking; labels; `stopped` on crash; removed on unload; status segments follow.
- [x] **W2.2 Harness** — `orrery-harness`: the UI facade's `show` and `hide`; record runtime
  placements in the session and restore them on resume; draw default placements before the
  extensions are up; wire the view registry into the host.
- [x] **W2.3 Tools and command** — `orrery-tools`: core `ui.show`, `ui.hide`, searchable
  (decision 0082), each surface checked against its element's schema. The `/ui` command: list,
  move, hide, save as config. Built as text subcommands; the `m`/`h`/`s` keys wait for a
  picker with per-row keys.
- [x] **W2.4 Supervisor** — `orrery-host-rpc`: `resident` → `idle_after: None`; the crash marks
  the extension's surfaces `stopped`, a restart (`LifeEvent::Restarted`) `live` again, an unload
  removes them. `session/read` ends with the placed surfaces' text form (not a grader's read).
- [x] **W2.5 Json and headless** — `orrery-agui` and the json client: `orrery.placed`,
  `orrery.unplaced`, the text form beside each node.
- [x] **W2.6 SDKs** — `orrery-ext-sdk` and `@getorrery/ext`: `ui.show`, `ui.hide`, binding tests.

### Wave 3 · Clients
- [x] **W3.1 Drawing, Rust** — `orrery-cells`: the fallback order, the text form, panes and
  band, `chart`, `raster`, `image` (through `orrery-anim`), `stopped`.
- [x] **W3.2 ratatui** — the split layout, focus, scroll kept per pane, folding at narrow
  widths.
- [x] **W3.3 Drawing, TS + Ink** — `@getorrery/cells` and Ink, at parity.
- [x] **W3.4 `@getorrery/chat`** — Cloud web (a column pane, the band above the composer) and the
  phone (a sheet opened from a chip above the composer).
- [ ] **W3.5 ADE** — the paired pull request in `kouji-dev/orrery-ade` (agent mode).
- [x] **W3.6 Conformance** — fixtures for every placement, the fallback order, each new kind and
  `stopped`; `extensions/examples/node-client` updated.

### Wave 4 · Docs, example, proof
- [x] **W4.1 Docs** — `docs-site/extend`: a "Show things: placements" page, `ui.show` on "Tell
  the person", `resident` on the manifest page; `reference/cli.md` (`/ui`); each page's Limits
  (resident costs a process, one client draws, third-party clients without the new shapes show
  no panes, images need a graphics protocol, the agent's placements cost tokens).
  `node scripts/site/build-docs.mjs`.
- [x] **W4.2 Example** — `extensions/examples/ci-watch` (Python, raw JSON-RPC): a resident
  extension with a right pane, a band row, a status segment and a key.
- [ ] **W4.3 Proof** — ConPTY at 80 and 40 columns: `ci-watch`'s pane drawn while it loads, the
  agent opens a chart pane, `/ui` moves and saves it, restart restores it, a crash shows
  `stopped`. `run -p --json`: `orrery.placed` with its text form. `serve` + `attach`: a second
  client draws the same placements; a client lacking `chart` draws the fallback. An old session
  whose extension is uninstalled draws its fallback or its text.
- [ ] **W4.4 Mockups** — the boards lose their "not built" mark as each element ships;
  `tui-sheet-next.js` defs move into the sheet and the conformance source.

## Risks

- **Sealing.** `architecture.md` §6.1 seals surfaces when their turn settles. A placed surface
  must not belong to a turn (decision 0087 §3), or its updates are refused.
- **Parking.** A non-resident extension's surfaces go quiet without saying so (decision 0089).
- **Startup.** Extensions come up after the screen (decision 0071); without default placements,
  panes would pop in.
- **Third-party clients.** Their manifests stay valid, so nothing refuses a client that has not
  added panes and the band: they simply do not show on it (decision 0087).
- **Naming.** "View" already means the view bindings (§6.7) and the agent views in the footer
  (decisions 0031 and 0033). Use "placement" for where something goes, everywhere.
- **Tokens.** The agent's placements stay in its history; its tools are searchable, not
  declared.
- **Imitation.** A pane can look like something it is not. Labels always show, and `input`,
  `consent` and `trust` take nothing from anyone.
- **Size.** Images are inline and stay in the session; decision 0050's limits apply.

## Done when

- Every box above is ticked and the specs each wave wrote pass.
- `ci-watch` and the agent each place a pane in the TUI, the ADE, Cloud web and the phone, and
  in `run -p --json`.
- An old session draws after its extension is gone.
- `node scripts/site/build-docs.mjs` passes.

## State

Wave 0's decisions written 2026-10-31. Built 2026-10-31, not committed (waiting for review):
Waves 1–3 (W3.5, the ADE, waits for its paired pull request), W4.1 docs, W4.2 `ci-watch`.
W4.3 proven in part: `tests/conpty/placements.py` passes at 120, 80 and 40 columns (`ci-watch`
fills its declared pane and band row, the agent finds `ui.show` and opens a chart pane, `/ui move`
writes config, a crash shows `stopped`, `/ext restart` brings it back, a resume draws the agent's
placement where config moved it); `run -p --json` emits `orrery.placed` with its text form, and
`run -p` prints nothing for it. Not yet run: `serve` + `attach` with a second client, and an old
session after its extension is uninstalled. W4.4 (mockups lose "not built") not started: the
boards keep the canvas's exact bytes, so it goes through a canvas sync.
Found by the proof and fixed: `ui/*` during `ext/load` was refused (now held, then replayed);
status segments set before the screen were lost; the CLI never passed `[ui.placements]`,
`[ui.<element>]`, `[views]` or `resident` to the harness; a stopped band row lost its mark at 40
columns.
