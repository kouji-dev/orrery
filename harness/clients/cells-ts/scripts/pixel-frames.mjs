#!/usr/bin/env node
/**
 * Generate `src/pixel_frames.ts` from the ratatui client's generated
 * `widgets/pixel_frames.rs`, so both clients draw the same frames.
 *
 * Usage: node scripts/pixel-frames.mjs
 */

import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const src = join(here, "../../ratatui/src/widgets/pixel_frames.rs");
const dst = join(here, "../src/pixel_frames.ts");
const rs = readFileSync(src, "utf8");

/** A Rust struct literal body as a JS value. */
function value(body) {
  const js = body
    .replace(/&\[/g, "[")
    .replace(/(\b[a-z_]+):/g, '"$1":')
    .replace(/,(\s*[\]}])/g, "$1");
  return Function(`"use strict"; return ({${js}});`)();
}

const out = [];
out.push("/**");
out.push(" * The design's pixel mark, agent states and wordmark, as frames. **Generated**");
out.push(" * by `scripts/pixel-frames.mjs` from the ratatui client's `widgets/pixel_frames.rs`;");
out.push(" * do not edit by hand.");
out.push(" */");
out.push("");
out.push("/** One animation: its speed, its palette and its frames. */");
out.push("export interface Anim {\n  name: string;\n  fps: number;\n  palette: readonly number[];\n  frames: readonly (readonly string[])[];\n}");
out.push("");
out.push("/** A still image: the wordmark. */");
out.push("export interface Still {\n  palette: readonly number[];\n  rows: readonly string[];\n}");
out.push("");

for (const m of rs.matchAll(/pub const ([A-Z_]+): usize = (\d+);/g)) out.push(`export const ${m[1]} = ${m[2]};`);
const anims = [];
for (const m of rs.matchAll(/pub const ([A-Z_]+): (Anim|Still) = \2 \{([\s\S]*?)\n\};/g)) {
  const v = value(m[3]);
  out.push(`export const ${m[1]}: ${m[2]} = ${JSON.stringify(v)};`);
  if (m[2] === "Anim") anims.push(m[1]);
}
for (const m of rs.matchAll(/pub const ([A-Z_]+): &\[&Anim\] = &\[([^\]]*)\];/g)) {
  const names = m[2].split(",").map((s) => s.trim().replace(/^&/, "")).filter(Boolean);
  out.push(`export const ${m[1]}: readonly Anim[] = [${names.join(", ")}];`);
}
writeFileSync(dst, `${out.join("\n")}\n`);
console.log(`wrote ${dst}: ${anims.length} animations`);
