# design/

A synced copy of the Orrery **Design canvas** on claude.ai. That canvas is the source; this folder is
a snapshot of it, refreshed on request.

- `canvas.json`: the canvas index (artboards, their frames, order, notes).
- `*.dc.html`: one file per artboard (a Design Component page). They render inside the canvas
  editor; on their own they lack its `support.js` runtime.
- `system/`: the shared design system every artboard links: `tokens.css`, `base.css`, `layout.css`,
  `components.css` and `components.js` (plus `sessions.js`, the demo sessions the prototypes share).
  The four CSS files mirror `@getorrery/styles` (`pnpm -C ui/styles sync-design`), not the canvas: a sync
  takes the canvas's `components.js` (its elements, e.g. `<orr-logo>`) and re-embeds the package CSS.
  `<orr-logo shader>` paints the mark with the extensions colour field (the level spectrum, or `color`, under
  the streak texture, embedded in `components.js` at 320 × 160); the Cloud landing uses it on the plans and the relay, the ADE page on its two plans.
- `brand/`: the logo motion set (`brand/motion/<mark>/<state>.svg` and `<state>-pixel.svg`, five marks ×
  ten states) and `brand/shader/streaks.jpg`, the light-streak texture under the landing colour fields.
- `landing-brand/`, `landing-platform/`: images the landing artboards use (model logos, marks, screenshots).
  The compare page draws the agents' own marks (Claude Code, Codex, OpenCode, Pi, from `@lobehub/icons`, MIT)
  inline, so they need no file on the canvas; the site keeps them as `landing/brand/agent-*.svg`.
- `harness/tui-sheet.js`: the TUI sheet the `H1`/`H2`/`HS` artboards render with.
- `harness/tui-sheet-next.js`: elements **designed but not built yet** (plan 41, the open UI: `pane`, `band`,
  `chart`, `raster`, `image`, `/ui`), and the plan 42 catalog boards (built; their defs have not moved into the sheet yet), loaded after the sheet. It stays out of the conformance source, so no
  client is tested against it until the element is built; then its defs move into the sheet.
  `tools/harness/bake.mjs` bakes a def into its `H1`/`H2`/`HS` board.

**Designed, not built (no decision or plan yet; a proposal under review):** `ade/ade.dc.html#worktrees`, the ADE prototype in its `worktrees` start state. IDE mode grouped by repository, two levels (repository, then agents): a repository shows with no agent; each agent's second line says where it works, `checkout · <branch>` for the repository folder or the branch of its worktree; worktrees with no agent are not listed in the sidebar; the spawn dialog gains Worktree (new or existing) and Session (new, or resume one the tool lists). The rule drawn: the checkout can hold several agents, with a warning; any other worktree holds one, and shows as taken in the list. The demo data is `wtData()` in the prototype. Limits: the remove dialog is not drawn (no board draws today's); the flat Running / Not running view keeps the repository on the second line and does not say checkout or worktree.

**Built in part (harness plan 53, decisions 0140–0150):** `ade-terminal/ade-terminal.dc.html`, the ADE (`orrery --ade`) as one
terminal app. Each section says `built · plan 53` or `designed · not built · plan 53`; not built yet: layout mode, machines (the
list, adding one over SSH, a lost connection). Agents in tabs and nothing else built in; everything else is an extension. Drawn as an app in the terminal: a title bar
(the mark, the tabs, three buttons: New agent, Extensions, Machines), a header line per tab, panels for dialogs, fields, key caps,
status badges, and a key bar that lists every machine. One section per screen, on the TUI sheet's cells
(`harness/shared/tui-sheet.css`) and the `graphite` theme: first run (and no agent CLI found), an agent in a tab, new agent, tabs and
needs you, opening Orrery again, closing a tab, commands, keys, extensions (browse, loading, list unreachable, consent, installed
with an update that asks for more), an extension's view and its loading, stopped and refused states, layout, machines (list, add
over SSH and its failure, connection lost), quit, and 80 and 40 columns and mono. **Extensions are one list in two groups:**
Workspace (adds views and commands, works with every agent) and Orrery agent (tools, models, MCP: only for Orrery's own agent); the
list, the installed page and the consent each say which. The architecture it draws is
`harness/docs/research/one-product-architecture.html`. Limits: hand-written cells, not baked from the sheet's defs; the app's own
cell classes (buttons, badges, fields, key caps, the active tab) live in the page's style, from tokens, not in the sheet; no
`ade-terminal-components` page yet; the main screens are 120 columns in colour and only the last section draws 80, 40 and mono; the
window surface is not drawn; not synced to the Design canvas.

**Designed, not built (plan 41):** `H1-Chrome-31-pane`, `H1-Chrome-32-band`, `H1-Content-28-chart`,
`H1-Content-29-raster`, `H1-Content-30-image`, `H2-Feedback-37-placements`, `HS-Screen-panes`,
`HS-Screen-panes-narrow`, `ADE-15-placements`, `Cloud-04-placements`, `Phone-02-placements`, and the
`placements` state of the three prototypes (`App-11-Placements`, `CloudApp-16-Placements`,
`PhoneApp-16-Placements`, `PhoneApp-17-Placements-sheet`). Each board says so.

**Built (plan 42, the catalog `orrery/1`; marks dropped in W5.4):** `H1-Content-22…26` (their `plan 42` states), `H1-Content-33-box`,
`H1-Content-34-divider`, `H1-Content-35-tabs`, `H1-Content-36-ci-watch` (a composed panel in a pane and the band), `H2-Input-38-keys` (keys
inside a focused component), `H2-Feedback-39-states` (empty, loading, refused), `H1-Content-55-own-client` (an example client's
`acme.gantt` drawn natively, its fallback table in every other client, its text form) and `H1-Chrome-56-band-panels` (a composed panel
in the band: 3 rows, then `+N more`). Their defs are in `harness/tui-sheet-next.js`; `tools/harness/bake.mjs` bakes them. The web shell
and phone boards: `ADE-16-catalog` (rows 1–16) and `ADE-17-catalog-data` (rows 17–30: data, inputs, media, diff, custom; empty and
loading per data kind, a keyed table row, form validation, textarea typing), agent view and Cloud web, light and dark, each with the
catalog id → kouji-ui mapping (`harness/clients/chat-angular/src/lib/catalog.component.ts`); `Phone-03-catalog` and
`Phone-04-catalog-data`, the same in a bottom sheet with 44px targets. ADE-17 and Phone-04 are hand-written boards, not baked.

**Built (plan 42, the catalog kinds `orrery-cells` draws):** `H1-Content-40-heading`, `-41-text-spans`, `-42-badge`, `-43-callout`,
`-44-kv`, `-45-link`, `-46-code`, `-47-table`, `-48-tree`, `-49-stream`, `-50-stat`, `-51-files`, `-52-form`, `-53-textarea`,
`-54-task-pipeline`. Each state is the kind's ratatui snapshot (`harness/clients/ratatui/tests/snapshots/catalog__catalog-<id>*.snap`)
at 80 and 40 columns and in mono, drawn bare as the snapshots are. The widened kinds (47–49, 52, 54) and stat, files and textarea had
no snapshot when drawn: they follow `harness/clients/cells/src/catalog.rs` and the nodes in `tests/catalog.rs`. Their defs are in
`harness/tui-sheet-next.js`.

**Built (harness decision 0097, `landing/extensions/`):** `Landing-03-Extensions`, `-03b`, `Landing-04-Extension`, `-04b`.
One list, `extensions.json` on `kouji-dev/orrery-releases`; every entry `Listed`, no verified or built-in tier, no download
counts, listing is a pull request. A `state` strip above each board switches the states the pages draw (gallery: list, loading,
empty list, no match, failed; extension: found, loading, not found, failed). Sample entries are
`scripts/site/fixtures/extensions/several.json`. Not yet synced to the Design canvas.

**Designed, not built (plan 43, decisions 0098, 0099 §2 and 0100: finding, installing and updating extensions):** `H2-Sessions-40-extensions-manage`
(the TUI's `/extensions` as one list: ● ○ ↑ marks and subtitles, filters All · Installed · Updates, `/` search, Space selection, one
consent for a batch, per-extension progress and the summary, the required roles, remove keeping the configuration, loading,
offline, a failed list and every refusal with its fix; def `ext-manage`), `H2-Feedback-38-ext-updates` (the update notice at open:
update all, review, updating, a loaded extension restarting, failed, dismissed; def `ext-updates`); both at 80, 40 and mono, in
`harness/tui-sheet-next.js`, baked by `tools/harness/bake.mjs`; board 2.31 stays as built.
`H2-Sessions-41-required-roles` is built (plan 46 step 10, decisions 0103 and 0105): the first start's install as one line changing
in place, with a braille ring, ✓ and ✗, slow, the TUI it opens on, offline, one failed, Ctrl+C, an update (decision 0121) and not a terminal; def
`required-roles`, baked the same way. Also `App-05-Extensions` (now the ADE's
**Add-ons** page: Extensions and IDE add-ons, light and dark; it no longer mounts the prototype, whose dialog is still the built
Extensions one), `ADE-18-chat-extensions` (browse and install from the chat: `/extensions` and an agent's suggestion, agent view
and Cloud web) and `Phone-05-chat-extensions` (the same on the phone). The last three are hand-written boards, not baked.
`CloudApp-07-Extensions` (Cloud's per-machine page) is unchanged. Not yet synced to the Design canvas.

**Designed, not built (plan 43, decisions 0100/0101: one list, two tabs):** `App-05-Extensions` (Add-ons: two separate tabs, **Extensions**, the harness's only, every act through the harness, "via the harness · <machine>", and **IDE add-ons**, the ADE's own language servers, grammars and code servers with their own install and update, never mixed; Extensions: the ● ○ ↑ list, filters, search, a batch bar for several, one consent with untick, progress for each and a summary, `kinds` chips, the Comes-with-Orrery badge, both install commands, the required-roles strip; light and dark), `ADE-12-updates` §13 (the extension-updates toast beside the app update), `ADE-18-chat-extensions` §01b and `Phone-05-chat-extensions` §03 (the same list, several selected, one consent, batch progress), `ADE-19-first-run-roles` (new: the ADE's first run for a session store and a picked provider, the ADE being the client; installing, ready, offline with the commands, declined). Hand-written boards, not baked.

| Prefix | What |
|---|---|
| `Main`, `Tokens-*`, `System-00` | Overview, tokens, shared components |
| `ADE-00…19` | ADE design system: principles, color, type, shape, motion, brand, components, shell, keys, git, updates, extensions, placements, the catalog (16: rows 1–16, 17: rows 17–30), browse and install from the chat (18), first run: the required roles (19) |
| `App-*` | ADE screens (`App-00` Agent mode prototype, `App-01` Agent mode, `App-02` IDE mode, …) |
| `H1-Chrome-*`, `H1-Content-*` | Harness Tier 1 elements (TUI) |
| `H2-*` | Harness interactions: agent, context, sessions, input, feedback |
| `HS-Screen-*`, `HX-*` | Full TUI screens; light and system themes |
| `Cloud-00…04`, `CloudApp-00…15` | Orrery Cloud (control plane = web app): spec on the ADE system; `CloudApp-00-Prototype` is interactive (instances with a monthly price, providers configured centrally, sessions by repo, live changes, commit/push through permissions), `01…15` mount it at each state |
| `Phone-00…05`, `PhoneApp-00…15` | Phone (Orrery Cloud as a PWA): sizes, components, placements, the catalog and installing from the chat; `PhoneApp-00-Prototype` is interactive, `01…15` mount it at each state |
| `Landing-01…08` (`b` = 390 phone) | The harness site: home (hero = the levels stack from `CloudLanding-07`), docs, extensions, extension, changelog, 404, compare, ADE |
| `CloudLanding-01…07` | The Orrery Cloud site: home 1440 and 390 (hero = the orbit story from `CloudLanding-07`), changelog, 404, social card; `07-Hero-iso` is the isometric hero and levels story, dark and light |
| `Harness-00` | The TUI prototype |
| `Logo-*`, `Motion-01…05` | Logo explorations (rounds 1–3) and the motion sheets: every agent state plus loading, vector and pixel, per mark |

**Generator inputs are not here.** The scripts the generators run headless were frozen from the old
Claude Design export (2026-10-11):
- the TUI sheet is in `harness/clients/conformance/design/source/`;
- the mark is in `harness/clients/conformance/anim/source/`.

When a generator moves to reading the canvas, its frozen copy goes.

Synced 2026-10-31 with canvas version `1793452357-9ef1` (the plan 41 boards published from here). The baked `Landing-02-Home-phone`, `Landing-03-Changelog`,
`Landing-04-404` and `Landing-05-Platform` are gone from the canvas, so they are gone here; `tools/landing/bake.mjs`
still names them (and would overwrite the designed `Landing-01-Home`), so it is not run against this snapshot.
