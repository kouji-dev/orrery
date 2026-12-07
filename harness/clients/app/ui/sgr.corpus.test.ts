// The colour rewrites over every recorded session of the terminal corpus (harness/core/crates/orrery-node/tests/
// corpus/fixtures), cut at random places: nothing but SGR sequences changes. Under node, no dependency:
// `node --test harness/clients/app/ui/sgr.corpus.test.ts`. The shell's build skips `.test.` files.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node's own module
import { readdirSync, readFileSync } from "node:fs";
// @ts-ignore node resolves the .ts file itself
import { ANSI_DARK, colourState, faint, windowColours } from "./sgr.ts";

const DARK = { ansi: ANSI_DARK, fg: "#dee0e2", bg: "#121315" };
// The shell's tsconfig has no node or DOM types: these two are node's globals.
declare const URL: any;
declare const TextDecoder: any;
// @ts-ignore import.meta under node
const DIR = new URL("../../../core/crates/orrery-node/tests/corpus/fixtures/", import.meta.url);
const strip = (s: string) => s.replace(/\x1b\[[0-9;:]*m/g, "");
const fixtures: string[] = readdirSync(DIR).filter((f: string) => f.endsWith(".bin"));

test("the corpus has fixtures", () => assert.ok(fixtures.length > 0, "record them: harness/docs/manual-testing.md"));

for (const file of fixtures) {
  test(`window and terminal colours: only SGR changes in ${file}, in 50 random cuttings`, () => {
    const text = new TextDecoder().decode(readFileSync(new URL(file, DIR)));
    let seed = [...file].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 2147483648, 166);
    const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
    for (let k = 0; k < 50; k++) {
      const parts: string[] = [];
      for (let i = 0; i < text.length; ) {
        const n = 1 + Math.floor(rnd() * (k % 2 ? 16 : 4000));
        parts.push(text.slice(i, i + n));
        i += n;
      }
      const st = colourState();
      const win = parts.map((p) => windowColours(st, p, DARK)).join("") + st.carry;
      assert.equal(strip(win), strip(text), `window, ${file}, cutting ${k}`);
      const ft = { on: false, fg: "39", grey: false, carry: "" };
      const term = parts.map((p) => faint(ft, p)).join("") + ft.carry;
      assert.equal(strip(term), strip(text), `terminal, ${file}, cutting ${k}`);
    }
  });
}
