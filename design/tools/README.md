# design/tools

Generators for the artboards that are built rather than drawn. Each writes `.dc.html` files into a
`project/` folder that is then published to the Design canvas and copied into `design/`.

| Folder | Builds | Run |
|---|---|---|
| `cloud/` | The Orrery Cloud and phone prototypes (`CloudApp-00-Prototype`, `PhoneApp-00-Prototype`), their state boards and the Cloud/Phone spec pages, on the ADE design system recipes in `lib.mjs` | `node design/tools/cloud/proto.mjs design <out>/project` then `node design/tools/cloud/build-spec.mjs design <out>/project`; `node design/tools/cloud/smoke.mjs` (run from `design/tools/cloud`) clicks through every flow headlessly |
| `landing/` | The live landing site rendered headlessly (Playwright from `ade/`) and baked as `Landing-*` artboards | `node design/tools/landing/bake.mjs <repo root> <out>/project` |

`proto.mjs` also checks every start state: each `{{hole}}` and `sc-if`/`sc-for` must resolve.

**`cloud/` is stale (found 2026-10-31).** `proto.mjs` crashes on today's `design/`: `lib.mjs` looks for
an old mark path in `Main.dc.html`. Fed the `Main.dc.html` of its own commit, it rebuilds all 32 files
differently from the canvas copies. The canvas copies in `design/` (`CloudApp-*`, `PhoneApp-*`,
`Cloud-0*`, `Phone-0*`) are the source now: edit them directly, and never write the generator's
output over them. `harness/tui-sheet-next.js` and `tools/harness/bake.mjs` bake the plan 41 TUI boards.
