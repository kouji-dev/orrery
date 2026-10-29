# design/tools

Generators for the artboards that are built rather than drawn. Each writes `.dc.html` files into a
`project/` folder that is then published to the Design canvas and copied into `design/`.

| Folder | Builds | Run |
|---|---|---|
| `cloud/` | The Orrery Cloud and phone prototypes (`CloudApp-00-Prototype`, `PhoneApp-00-Prototype`), their state boards and the Cloud/Phone spec pages, on the ADE design system recipes in `lib.mjs` | `node design/tools/cloud/proto.mjs design <out>/project` then `node design/tools/cloud/build-spec.mjs design <out>/project`; `node design/tools/cloud/smoke.mjs` (run from `design/tools/cloud`) clicks through every flow headlessly |
| `landing/` | The live landing site rendered headlessly (Playwright from `ade/`) and baked as `Landing-*` artboards | `node design/tools/landing/bake.mjs <repo root> <out>/project` |

`proto.mjs` also checks every start state: each `{{hole}}` and `sc-if`/`sc-for` must resolve.
