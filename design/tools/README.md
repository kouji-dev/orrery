# design/tools

Generators for the artboards that are built rather than drawn. Each writes static pages (kouji-design rules:
no `{{holes}}`, `<sc-for>`, `<sc-if>` or `<dc-import>`) straight into their folder under `design/`.

| Folder | Builds | Run |
|---|---|---|
| `harness/` | The plan 41/42/43/46 TUI boards from `harness/shared/tui-sheet.js` + `tui-sheet-next.js`: `H1-*` into `harness-list-1/`, `H2-*` into `harness-list-2/`, `HS-Screen-*` into `harness/screen-*` | `node design/tools/harness/bake.mjs [board id …]` |
| `landing/` | The live landing site rendered headlessly (Playwright from `ade/`) and baked as `landing/` pages; its `data` mode writes `landing/home.data.js` and `landing/compare.data.js` from `design/landing/shared/data.js` | `node design/tools/landing/bake.mjs <repo root> <out>/project` · `node design/tools/landing/bake.mjs data <repo root>` |

**`cloud/` is retired (2026-11-10).** It generated the Cloud and phone prototypes (`CloudApp-00-Prototype`,
`PhoneApp-00-Prototype`) as canvas Design Components, their `dc-import` state boards and the Cloud/Phone spec
pages. It was already stale (it crashed on `design/` since 2026-10-31), and its output is the old form. The
prototypes are now design-system components, edited directly: `design-system/components/cloud-prototype.js` (`<ds-cloud-prototype>`)
and `phone-prototype.js` (`<ds-phone-prototype>`), with their markup and `DCLogic` class unchanged
and run by `design-system/dc-proto.js`. The state boards are static pages using those elements
(`<ds-cloud-prototype start="session" still="">`). The flows it smoke-tested are in the component's logic.
