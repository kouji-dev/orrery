# design/tools

Generators for the artboards that are built rather than drawn. Each writes static pages (kouji-design rules:
no `{{holes}}`, `<sc-for>`, `<sc-if>` or `<dc-import>`) straight into their folder under `design/`.

| Folder | Builds | Run |
|---|---|---|
| `harness/` | The plan 41/42/43/46 TUI boards from `harness/shared/tui-sheet.js` + `tui-sheet-next.js`, each written in place into its section: `H1-*` and `H2-*` into `harness/harness-components.dc.html` (`#chrome-placements`, `#content-*`, `#feedback-states`, `#input-keys`, `#extensions`, `#extensions-manage`), `HS-Screen-*` into `harness/harness.dc.html` (`#panes`, `#panes-narrow`). Only the board's own `<div>` and any missing braille dot rule change. `--check` writes nothing and exits 1 when a board differs from the sheet | `node design/tools/harness/bake.mjs [--check] [board id …]` |
| `landing/` | `data` mode: writes `landing/home.data.js` and `landing/compare.data.js` (the live site's data) from `design/landing/shared/data.js`, the data the sections of `design/landing/landing.dc.html` draw (`#home`, `#compare`, `#extensions`, `#docs`). Render mode: snapshots the live site headlessly (Playwright from `ade/`) into a scratch `<out>/project`, to compare with the sections `#home`, `#home-phone`, `#changelog` and `#not-found`; it never writes into `design/` | `node design/tools/landing/bake.mjs data <repo root>` · `node design/tools/landing/bake.mjs <repo root> <out>/project` |

**Limits of the harness bake.** It finds a board by its eyebrow (`List 1 · 31 · …`) or as the section's only
board, and fails with the section's name when it cannot. Five boards carry edits made after their last bake
(`H1-Chrome-31-pane`, `H1-Chrome-32-band`, `HS-Screen-panes` with the 40-grid Monogram,
`H2-Sessions-40-extensions-manage`, `H2-Feedback-38-ext-updates`): `--check` lists them, and baking them, or
running with no id, overwrites those edits. Bake by id, and run `--check` first.

**`cloud/` is retired (2026-11-10).** It generated the Cloud and phone prototypes (`CloudApp-00-Prototype`,
`PhoneApp-00-Prototype`) as canvas Design Components, their `dc-import` state boards and the Cloud/Phone spec
pages. It was already stale (it crashed on `design/` since 2026-10-31), and its output is the old form. The
prototypes are now design-system components, edited directly: `design-system/components/cloud-prototype.js` (`<ds-cloud-prototype>`)
and `phone-prototype.js` (`<ds-phone-prototype>`), with their markup and `DCLogic` class unchanged
and run by `design-system/dc-proto.js`. The state boards are static pages using those elements
(`<ds-cloud-prototype start="session" still="">`). The flows it smoke-tested are in the component's logic.
