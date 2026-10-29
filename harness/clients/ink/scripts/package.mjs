// Assemble the installable package: `pkg/` holds what `orrery install` copies —
// the manifest, the built bundle and the marker that makes `dist/index.js` an
// ES module. The bundle is self-contained except for one native addon,
// `@resvg/resvg-js` (it rasterises the mark's vector; esbuild leaves it
// external). pnpm's symlinked node_modules is not something an installer can
// copy, so the addon and the build for this platform (its `resvg-js-<os>-<cpu>`
// sibling) are copied in as real files, into `pkg/node_modules/@resvg/`.
// A package built here carries this platform's build only; without the addon
// the client still starts and draws the pixel mark.
//
//     pnpm -C harness/clients/ink run package
//     orrery install ./harness/clients/ink/pkg
import { copyFileSync, cpSync, mkdirSync, readdirSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const pkg = join(root, "pkg");
rmSync(pkg, { recursive: true, force: true });
mkdirSync(join(pkg, "dist"), { recursive: true });
copyFileSync(join(root, "orrery.toml"), join(pkg, "orrery.toml"));
copyFileSync(join(root, "dist", "index.js"), join(pkg, "dist", "index.js"));
writeFileSync(join(pkg, "package.json"), '{ "type": "module" }\n');

// `@resvg/resvg-js` and its platform builds: siblings in the real @resvg/ folder.
const resvg = realpathSync(dirname(createRequire(join(root, "package.json")).resolve("@resvg/resvg-js/package.json")));
const scope = dirname(resvg);
const shipped = readdirSync(scope).filter((n) => n.startsWith("resvg-js"));
for (const name of shipped) {
  cpSync(join(scope, name), join(pkg, "node_modules", "@resvg", name), { recursive: true, dereference: true });
}
console.log(`packaged ${pkg} (with @resvg/${shipped.join(", @resvg/")})`);
