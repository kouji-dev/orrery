// node --test harness/clients/app/ui/sdk/places.test.ts (the shell's build skips `.test.` files; its tsconfig has no
// node types, hence the ignores).
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { findPlace, placeIn } from "./places.ts";

const FILE = ["import a", "", "export function total(cart) {", "  let sum = 0;", "  for (const l of cart) {", "    sum += l.price;", "  }", "  return round(sum);", "}", "", "export const NAME = 1;", ""];
const text = (lines: string[], eol = "\n") => lines.join(eol);
/** The comment on `return round(sum);`, line 8. */
const place = placeIn("src/total.ts", text(FILE), [8, 8]);

test("a place takes its own words and three lines each side", () => {
  assert.deepEqual(place, { file: "src/total.ts", lines: [8, 8], side: "new", quote: "  return round(sum);", before: "  for (const l of cart) {\n    sum += l.price;\n  }", after: "}\n\nexport const NAME = 1;" });
});

test("1. at its lines: the same", () => {
  assert.deepEqual(findPlace(place, text(FILE)), { lines: [8, 8], as: "same" });
});

test("2. lines added above: moved", () => {
  assert.deepEqual(findPlace(place, text(["// new", "// lines", ...FILE])), { lines: [10, 10], as: "moved" });
});

test("3. the line itself rewritten: changed, between its neighbours; deleted: the line that took its place", () => {
  const now = [...FILE];
  now.splice(7, 1, "  const r = round(sum);", "  return r;");
  assert.deepEqual(findPlace(place, text(now)), { lines: [8, 9], as: "changed" });
  now.splice(7, 2);
  assert.deepEqual(findPlace(place, text(now)), { lines: [8, 8], as: "changed" });
});

test("4. gone with its neighbours, an empty file, a place with no line: not found", () => {
  assert.equal(findPlace(place, "nothing\nhere"), null);
  assert.equal(findPlace(place, ""), null);
  assert.equal(findPlace({ file: "src/total.ts" }, text(FILE)), null);
  assert.equal(findPlace({ at: "T-1", label: "Ticket 1", quote: "import a" }, text(FILE)), null);
  assert.equal(findPlace({}, text(FILE)), null);
});

test("a } alone needs a neighbour", () => {
  const one = { file: "a.ts", lines: [3, 3] as [number, number], quote: "}" };
  assert.equal(findPlace(one, "f() {\n  x();\n}"), null);
  assert.deepEqual(findPlace({ ...one, before: "f() {\n  x();" }, "f() {\n  x();\n}"), { lines: [3, 3], as: "same" });
});

test("found twice is not found, even at its own line; a neighbour that matches one of them tells", () => {
  const bare = { file: "a.ts", lines: [1, 1] as [number, number], quote: "call(one);" };
  assert.equal(findPlace(bare, "call(one);\nx\ncall(one);"), null);
  assert.deepEqual(findPlace({ ...bare, after: "y" }, "call(one);\nx\ncall(one);\ny"), { lines: [3, 3], as: "moved" });
});

test("the same block inserted above does not take the comment", () => {
  const block = ["on(a) {", "  save(a);", "}"];
  const was = ["start", ...block, "end"];
  const p = placeIn("a.ts", text(was), [3, 3]);
  // Its own line, 3, is now in the copy.
  const now = ["start", ...block, "", ...block, "end"];
  assert.deepEqual(findPlace(p, text(now)), null);
  const later = placeIn("a.ts", text(["start", "one", ...block, "end"]), [4, 4]);
  assert.deepEqual(findPlace(later, text(["start", ...block, "one", ...block, "end"])), { lines: [7, 7], as: "moved" });
});

test("CRLF and LF read the same", () => {
  assert.deepEqual(findPlace(place, text(FILE, "\r\n")), { lines: [8, 8], as: "same" });
  assert.deepEqual(findPlace(placeIn("src/total.ts", text(FILE, "\r\n"), [7, 9]), text(["// new", ...FILE])), { lines: [8, 10], as: "moved" });
});

test("a cut quote still finds all its lines", () => {
  const long = Array.from({ length: 60 }, (_, i) => `const value${i} = ${i};`);
  const p = placeIn("a.ts", text(["head", ...long, "tail"]), [2, 61]);
  assert.ok(p.quote!.endsWith("…") && p.quote!.split("\n").length === 40);
  assert.deepEqual(findPlace(p, text(["// new", "head", ...long, "tail"])), { lines: [3, 62], as: "moved" });
  const minified = "x".repeat(5000);
  assert.deepEqual(findPlace(placeIn("a.js", minified, [1, 1]), `// new\n${minified}`), { lines: [2, 2], as: "moved" });
});

test("1,000 places in 10,000 lines take under 30 ms", () => {
  const lines = Array.from({ length: 10_000 }, (_, i) => (i % 3 === 2 ? "  }" : `  const line${i} = read(${i});`));
  const now = text(["// one more", ...lines]);
  const places = Array.from({ length: 1000 }, (_, i) => placeIn("big.ts", text(lines), [i * 10 + 1, i * 10 + 2]));
  const started = Date.now();
  const found = places.filter((p) => findPlace(p, now)?.as === "moved").length;
  const took = Date.now() - started;
  assert.equal(found, 1000);
  assert.ok(took < 30, `took ${took} ms`);
});
