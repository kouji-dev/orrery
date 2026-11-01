#!/usr/bin/env node
// Build a plain TS package for npm: `node <root>/scripts/release/build-lib.mjs <entry.ts>...`, run in the package dir.
// JS: esbuild (ESM, deps external, extensionless imports resolved). Types: tsc via tsconfig.build.json. Output: dist/.
import { build } from "esbuild";
import { execFileSync } from "node:child_process";
import { rmSync } from "node:fs";
import { createRequire } from "node:module";

const entries = process.argv.slice(2);
if (!entries.length) {
  console.error("build-lib: pass at least one entry file, e.g. `build-lib.mjs src/index.ts`");
  process.exit(1);
}
rmSync("dist", { recursive: true, force: true });
await build({
  entryPoints: entries,
  outdir: "dist",
  outbase: entries[0].includes("/") ? entries[0].slice(0, entries[0].lastIndexOf("/")) : ".",
  bundle: true,
  splitting: true,
  packages: "external",
  format: "esm",
  platform: "neutral",
  target: "es2022",
  mainFields: ["module", "main"],
  sourcemap: false,
});
const tsc = createRequire(import.meta.url).resolve("typescript/bin/tsc", { paths: [process.cwd()] });
execFileSync(process.execPath, [tsc, "-p", "tsconfig.build.json"], { stdio: "inherit" });
